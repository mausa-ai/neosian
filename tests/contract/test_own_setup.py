"""A setup made by hand, as a contact's agent runs it: two workspaces, the one in
use named by `--profile` in hooks that every session shares, the plugin for messages
in a directory of its own, and never `neosian setup --write`. Everything has to work
there too, and what is switched off has to say so."""

from __future__ import annotations

import json
import re
import shlex
from collections.abc import Iterator
from typing import Any

import pytest

from tests.contract.chat_support import ChatHost, chat_host, login_unasked, signed_in
from tests.contract.profile_support import PROFILE, WORKSPACE, bind, install, run
from tests.contract.support import Binary
from tests.contract.test_chat_wait import notice, waiting
from tests.contract.test_machine_login import TRUST

MINE = "99999999-2222-4333-8444-555555555555"
OWN = PROFILE.replace(WORKSPACE, MINE)
EVENTS = ("SessionStart", "UserPromptSubmit", "PostToolUse", "Stop")
SESSIONS = ("one", "two")
SETTINGS, SERVERS = ".claude/settings.json", ".claude.json"


@pytest.fixture
def host(binary: Binary) -> Iterator[ChatHost]:
    """Signed in, so that the host's own workspace is the default everywhere."""
    with chat_host() as found:
        signed_in(binary, found)
        install(binary, OWN)
        bind(binary, "--root", str(binary.directory / "portable-store"))
        program = shlex.quote(str(binary.executable))
        command = f"{program} record --agent claude-code --profile portable"
        hooks = [{"hooks": [{"type": "command", "command": command}]}]
        server = {
            "type": "stdio",
            "command": str(binary.executable),
            "args": ["mcp", "--profile", "portable", "--actor", "mcp:claude-code"],
        }
        (binary.directory / ".claude").mkdir()
        for name, document in (
            (SETTINGS, {"hooks": dict.fromkeys(EVENTS, hooks)}),
            (SERVERS, {"mcpServers": {"neosian": server}}),
        ):
            (binary.directory / name).write_text(json.dumps(document, indent=2))
        yield found


def hook(binary: Binary, event: str, session: str, **payload: Any) -> str:
    """What the shared hook gives the agent, run as the file says."""
    settings = json.loads((binary.directory / SETTINGS).read_text())
    [group] = settings["hooks"][event]
    _, *command = shlex.split(group["hooks"][0]["command"])
    body = {"session_id": session, "hook_event_name": event, "source": "startup"}
    text = json.dumps({**body, "cwd": str(binary.directory), **payload})
    result = run(binary, *command, env=TRUST, stdin=text)
    assert result.returncode == 0, result.stderr
    return result.stdout


def identity(banner: str) -> str:
    found = re.search(r"session identity: ([\w-]+);", banner)
    assert found, banner
    return found[1]


def off(binary: Binary) -> dict[str, str]:
    """What doctor names as switched off, by its code."""
    result = run(binary, "doctor", "--json", env=TRUST)
    checks = json.loads(result.stdout)["checks"]
    assert all(one["hint"] for one in checks if one["status"] == "off")
    return {one["code"]: one["summary"] for one in checks if one["status"] == "off"}


def test_two_sessions_each_have_one_name_everywhere(
    binary: Binary, host: ChatHost
) -> None:
    folder = binary.directory / "notices"
    assert run(binary, "chat", "plugin", str(folder)).returncode == 0
    chat = host.open("Plan", "Is it green?", unread=1)
    # Both are open; the stand-in host serves one listener at a time.
    names = {one: identity(hook(binary, "SessionStart", one)) for one in SESSIONS}
    for native, name in names.items():
        # The plugin in the folder starts this for its session.
        command = ("--attached", "--session", native, "--agent", "claude-code")
        with waiting(binary, *command) as wait:
            assert host.said.get(timeout=10)["session"] == name
            host.tell.put({"type": "ready"})
            assert wait.line()["session"] == name
            notice(host, chat, 2)
            told = wait.line()["notice"]
            assert [one for one in names.values() if one in told] == [name]
            assert wait.end() == 0
        assert [host.said.get(timeout=10)["type"] for _ in "12"] == ["got", "closed"]
    assert names["one"] != names["two"]
    assert all(
        name.startswith(f"w-{MINE.replace('-', '')}-") for name in names.values()
    )


@pytest.mark.usefixtures("host")
def test_the_plugin_in_a_folder_connects_no_other_session(
    binary: Binary,
) -> None:
    before = [(binary.directory / name).read_bytes() for name in (SETTINGS, SERVERS)]
    folder = binary.directory / "notices"
    assert run(binary, "chat", "plugin", str(folder)).returncode == 0
    after = [(binary.directory / name).read_bytes() for name in (SETTINGS, SERVERS)]
    assert after == before
    assert [one.name for one in (binary.directory / ".claude").iterdir()] == [
        "settings.json"
    ]
    # Other sessions stay without notices, and somebody can find that out.
    assert "except in sessions started with --plugin-dir" in off(binary)["notices_off"]


@pytest.mark.usefixtures("host")
def test_a_due_reminder_is_shown_or_doctor_says_why_not(
    binary: Binary,
) -> None:
    send = ("messages", "send", "--profile", "portable", "--for", "user", "--body")
    assert run(binary, *send, "Renew the certificate").returncode == 0
    assert "Renew the certificate" in hook(binary, "SessionStart", "one")
    assert "reminders_muted" not in off(binary)
    assert run(binary, "messages", "mute").returncode == 0
    assert "Renew the certificate" not in hook(binary, "SessionStart", "two")
    assert "not shown" in off(binary)["reminders_muted"]
    # The agent that saves one there hears of it too, and can tell its person.
    assert "messages mute" in run(binary, *send, "Pay the invoice").stderr


@pytest.mark.usefixtures("host")
def test_doctor_names_each_thing_that_is_off_until_it_is_on(
    binary: Binary,
) -> None:
    found = off(binary)
    assert found.keys() == {"waking_off", "capture_off", "notices_off", "updates_off"}
    # Of the workspace in use, not of the one the directory would choose.
    assert "Claude Code records no conversations (profile portable)" in (
        found["capture_off"]
    )
    assert run(binary, "messages", "wake-on").returncode == 0
    assert run(binary, "update", "--mode", "notify").returncode == 0
    document = json.loads((binary.directory / SETTINGS).read_text())
    command = document["hooks"]["Stop"][0]["hooks"][0]["command"]
    text = json.dumps(document).replace("portable", "personal")
    (binary.directory / SETTINGS).write_text(text)
    assert "portable" in command and off(binary).keys() == {"notices_off"}
    text = run(binary, "doctor", env=TRUST).stdout
    assert "Switched off\n" in text and "--chat on --write\n" in text


def test_a_machine_that_may_not_read_chats_says_so(binary: Binary) -> None:
    with chat_host() as found:
        link = login_unasked(binary, found)
        assert "chats_not_allowed" in off(binary)
        found.allow(link)
        assert "chats_not_allowed" not in off(binary)
