"""What setup, a session's start and the tool do on an account with chats."""

from __future__ import annotations

import json
import sys
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

from tests.contract.chat_support import (
    ChatHost,
    chat,
    chat_host,
    login,
    login_unasked,
    signed_in,
)
from tests.contract.profile_support import run
from tests.contract.support import Binary
from tests.contract.test_machine_login import TRUST

pytestmark = pytest.mark.contract
PLUGIN = "neosian-chat@neosian-chat-local"


@pytest.fixture
def host() -> Iterator[ChatHost]:
    with chat_host() as found:
        yield found


def claude(binary: Binary) -> dict[str, str]:
    """A CLI-only double that writes what Claude's own commands write."""
    commands = binary.directory / "commands"
    commands.mkdir()
    (binary.directory / ".claude").mkdir()
    script = commands / "claude"
    script.write_text(f"""#!{sys.executable}
import json, os, pathlib, sys
args = sys.argv[1:]
home = pathlib.Path(os.environ["HOME"])
with (home / "commands.jsonl").open("a") as out:
    out.write(json.dumps(args) + "\\n")
def edit(path, change):
    doc = json.loads(path.read_text()) if path.exists() else {{}}
    change(doc)
    path.write_text(json.dumps(doc))
if args[:2] == ["plugin", "install"]:
    edit(home / ".claude/settings.json",
         lambda d: d.setdefault("enabledPlugins", {{}}).update({{args[2]: True}}))
if args[:2] == ["mcp", "add-json"]:
    edit(home / ".claude.json",
         lambda d: d.setdefault("mcpServers", {{}}).update({{args[4]: json.loads(args[5])}}))
""")
    script.chmod(0o700)
    return {**TRUST, "PATH": str(commands)}


def setup(binary: Binary, env: dict[str, str], *args: str) -> dict[str, Any]:
    result = run(binary, "setup", "--write", "--json", *args, env=env)
    assert result.returncode == 0, (result.stdout, result.stderr)
    envelope: dict[str, Any] = json.loads(result.stdout)
    return envelope


def server(binary: Binary, client: str = "claude-code") -> dict[str, Any]:
    path = {"claude-code": ".claude.json", "cursor": ".cursor/mcp.json"}[client]
    document = json.loads((binary.directory / path).read_text())
    entry: dict[str, Any] = document["mcpServers"]["neosian"]
    return entry


def settings(binary: Binary) -> Any:
    path: Path = binary.directory / ".claude/settings.json"
    return json.loads(path.read_text()) if path.exists() else {}


def test_setup_adds_message_notices_where_the_host_has_chats(
    binary: Binary, host: ChatHost
) -> None:
    env = claude(binary)
    setup(binary, env, "--client", "claude-code")
    assert PLUGIN not in settings(binary)["enabledPlugins"]
    signed_in(binary, host)
    setup(binary, env, "--client", "claude-code")
    assert settings(binary)["enabledPlugins"][PLUGIN] is True
    root = binary.directory / ".claude/neosian-chat"
    bridge = json.loads((root / "plugin/bridge.json").read_text())
    assert Path(bridge["neosian"]).resolve() == binary.executable
    market = json.loads((root / ".claude-plugin/marketplace.json").read_text())
    assert market["name"] == PLUGIN.partition("@")[2]
    # Refresh brings an older plugin to this release, and leaves one alone
    # that the person turned off.
    script = root / "plugin/hooks/register.js"
    shipped = script.read_text()
    script.write_text("// older")
    result = run(binary, "setup", "--refresh", "--json", env=env)
    parts = json.loads(result.stdout)["clients"][0]["parts"]
    assert {"chat": "update"}.items() <= {p["kind"]: p["action"] for p in parts}.items()
    assert script.read_text() == shipped
    document = settings(binary)
    document["enabledPlugins"][PLUGIN] = False
    (binary.directory / ".claude/settings.json").write_text(json.dumps(document))
    script.write_text("// older")
    setup(binary, env, "--client", "claude-code")
    run(binary, "setup", "--refresh", "--json", env=env)
    assert settings(binary)["enabledPlugins"][PLUGIN] is False
    assert script.read_text() == "// older"


def test_a_messages_only_account_connects_chats_and_nothing_else(
    binary: Binary, host: ChatHost
) -> None:
    env = claude(binary)
    (binary.directory / ".cursor").mkdir()
    host.plan = "messages"
    login(binary, host, host.allow)
    rows = setup(binary, env, "--yes")["clients"]
    assert {row["client"] for row in rows} == {"claude-code", "cursor"}
    assert all(row["hooks"] is None for row in rows)
    for client in ("claude-code", "cursor"):
        actor = f"mcp:{client}"
        assert server(binary, client)["args"] == [
            "mcp",
            "--tools",
            "chat",
            "--actor",
            actor,
        ]
    assert settings(binary) == {"enabledPlugins": {PLUGIN: True}}
    # Nothing starts a turn in Cursor, so it hears of messages at its own.
    hooks = json.loads((binary.directory / ".cursor/hooks.json").read_text())["hooks"]
    assert all("record --tools chat" in one[0]["command"] for one in hooks.values())
    checked = run(binary, "setup", "--check", "--json", env=env)
    assert json.loads(checked.stdout)["issues"] == [], checked.stdout
    text = run(binary, "status", env=env)
    assert text.returncode == 0, text.stderr
    doctor = run(binary, "doctor", "--json", env=env)
    agents = [c for c in json.loads(doctor.stdout)["checks"] if c["name"] == "agents"]
    assert agents[0]["summary"].startswith("2/2 installed"), agents
    refreshed = run(binary, "setup", "--refresh", "--json", env=env)
    clients = json.loads(refreshed.stdout)["clients"]
    assert [one["result"] for one in clients] == ["current"] * len(clients)
    # A second setup changes nothing; a named store connects memory as ever.
    setup(binary, env, "--yes")
    assert "--tools" in server(binary, "cursor")["args"]
    setup(binary, env, "--client", "cursor", "--root", str(binary.home))
    assert "--tools" not in server(binary, "cursor")["args"]
    assert "--tools" not in (binary.directory / ".cursor/hooks.json").read_text()


def test_a_client_with_local_memory_keeps_it_on_a_messages_only_account(
    binary: Binary, host: ChatHost
) -> None:
    env = claude(binary)
    setup(binary, env, "--client", "claude-code")
    before, hooks = server(binary), settings(binary)["hooks"]
    host.plan = "messages"
    login(binary, host, host.allow)
    setup(binary, env, "--client", "claude-code")
    assert (server(binary), settings(binary)["hooks"]) == (before, hooks)
    assert settings(binary)["enabledPlugins"][PLUGIN] is True


def test_connect_installs_the_notices(binary: Binary, host: ChatHost) -> None:
    env = claude(binary)
    signed_in(binary, host)
    # Nothing to install into yet, and nothing to complain about.
    alone = run(binary, "chat", "connect", env=env)
    assert (alone.returncode, alone.stderr) == (0, "")
    setup(binary, env, "--client", "claude-code")
    document = settings(binary)
    del document["enabledPlugins"][PLUGIN]
    (binary.directory / ".claude/settings.json").write_text(json.dumps(document))
    assert run(binary, "chat", "connect", env=env).returncode == 0
    assert settings(binary)["enabledPlugins"][PLUGIN] is True
    (binary.directory / "commands/claude").unlink()
    told = run(binary, "chat", "connect", env=env)
    assert told.returncode == 0 and "will be told" in told.stderr
    assert "Claude Code" in told.stderr


def test_notices_turned_off_stay_off(binary: Binary, host: ChatHost) -> None:
    env = claude(binary)
    signed_in(binary, host)
    setup(binary, env, "--client", "claude-code", "--claude-chat", "off")
    assert settings(binary)["enabledPlugins"][PLUGIN] is False
    assert (
        "neosian"
        in json.loads((binary.directory / ".claude.json").read_text())["mcpServers"]
    )
    # Neither a later setup nor allowing the machine again turns them on.
    setup(binary, env, "--client", "claude-code")
    assert run(binary, "chat", "connect", env=env).returncode == 0
    assert run(binary, "setup", "--refresh", "--json", env=env).returncode == 0
    assert settings(binary)["enabledPlugins"][PLUGIN] is False


def test_the_plugin_goes_to_a_folder_of_ones_own(binary: Binary) -> None:
    folder = binary.directory / "notices"
    for _ in range(2):  # Again after an update.
        written = run(binary, "chat", "plugin", str(folder))
        assert written.returncode == 0 and str(folder) in written.stdout
    bridge = json.loads((folder / "bridge.json").read_text())
    assert Path(bridge["neosian"]).samefile(binary.executable)
    shipped = Path("assets/clients/claude-chat")
    for path in (one for one in shipped.rglob("*") if one.is_file()):
        if path.name != "bridge.json":
            copy = folder / path.relative_to(shipped)
            assert copy.read_text() == path.read_text(), path
    other = binary.directory / "other"
    other.mkdir()
    (other / "mine.txt").write_text("kept")
    refused = run(binary, "chat", "plugin", str(other))
    assert refused.returncode == 1 and "something else" in refused.stderr
    assert [one.name for one in other.iterdir()] == ["mine.txt"]


def test_the_chat_only_server_answers_before_it_is_allowed(
    binary: Binary, host: ChatHost
) -> None:
    host.plan = "messages"
    link = login_unasked(binary, host)
    call = {"name": "chat", "arguments": {"command": "contacts"}}
    lines = [
        {"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {}},
        {"jsonrpc": "2.0", "id": 1, "method": "tools/list"},
        {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": call},
    ]
    stdin = "".join(json.dumps(line) + "\n" for line in lines)
    command = ("mcp", "--tools", "chat", "--actor", "mcp:pi")
    before = {path.name for path in binary.home.iterdir()}
    said = []
    for allowed in (False, True):
        if allowed:
            host.allow(link)
        result = run(binary, *command, env=TRUST, stdin=stdin)
        assert result.returncode == 0, result.stderr
        answers = [json.loads(line)["result"] for line in result.stdout.splitlines()]
        assert [one["name"] for one in answers[1]["tools"]] == ["chat", "board"]
        assert "never an" in answers[0]["instructions"]
        said.append(answers[2]["content"][0]["text"])
    assert "neosian chat connect" in said[0] and "Bo" in said[1]
    # It opens no store of its own.
    assert {path.name for path in binary.home.iterdir()} == before


def start(binary: Binary, event: str = "SessionStart") -> str:
    payload = {
        "session_id": "native-1",
        "hook_event_name": event,
        "source": "startup",
        "cwd": str(binary.directory),
        "prompt": "hello",
    }
    result = run(
        binary,
        "record",
        "--agent",
        "claude-code",
        env=TRUST,
        stdin=json.dumps(payload),
    )
    assert result.returncode == 0, result.stderr
    return result.stdout


@pytest.mark.parametrize("plan", [None, "messages"])
def test_a_session_starts_with_what_is_unread(
    binary: Binary, host: ChatHost, plan: str | None
) -> None:
    host.plan = plan
    signed_in(binary, host)
    assert "neosian chat:" not in start(binary)
    host.open("Secret title", "Hello", unread=1)
    first = start(binary)
    assert "[neosian chat: 1 chat with unread messages." in first
    assert "Secret title" not in first and "Bo" not in first
    host.open("Another", "Hello", unread=3)
    assert "2 chats with unread messages." in start(binary)
    assert "neosian chat:" not in start(binary, "UserPromptSubmit")
    # Asked for the chats and for the boards.
    host.refuse += [("/chat/chats", 503, "unavailable")] * 2
    assert "neosian chat:" not in start(binary)
    assert chat(binary, "status").returncode == 0
