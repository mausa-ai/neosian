"""Notices of chat messages in Codex, OpenCode and Pi, as setup keeps them."""

from __future__ import annotations

import json
import sys
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

from tests.contract.chat_support import ChatHost, chat_host, signed_in
from tests.contract.profile_support import run
from tests.contract.support import Binary
from tests.contract.test_machine_login import TRUST

pytestmark = pytest.mark.contract
CLIENTS = ("codex", "opencode", "pi")
FOLDERS = {
    "opencode": ".config/opencode/plugins/neosian-chat",
    "pi": ".pi/agent/extensions/neosian-chat",
}
EVERY = [part for client in CLIENTS for part in ("--client", client)]


@pytest.fixture
def host() -> Iterator[ChatHost]:
    with chat_host() as found:
        yield found


@pytest.fixture
def env(binary: Binary) -> dict[str, str]:
    for directory in (".codex", ".config/opencode", ".pi/agent", "commands"):
        (binary.directory / directory).mkdir(parents=True)
    script = binary.directory / "commands/codex"
    script.write_text(f"""#!{sys.executable}
import json, os, pathlib, sys
if sys.argv[1:3] == ["mcp", "add"]:
    name, command = sys.argv[3], sys.argv[sys.argv.index("--") + 1:]
    config = pathlib.Path(os.environ["HOME"], ".codex/config.toml")
    config.write_text(f"[mcp_servers.{{name}}]\\ncommand = {{json.dumps(command[0])}}\\n"
                      f"args = {{json.dumps(command[1:])}}\\n")
""")
    script.chmod(0o700)
    return {**TRUST, "PATH": str(script.parent)}


def setup(binary: Binary, env: dict[str, str], *args: str) -> dict[str, Any]:
    result = run(binary, "setup", "--json", *args, env=env)
    assert result.returncode == 0, (result.stdout, result.stderr)
    rows = json.loads(result.stdout)["clients"]
    return {row["client"]: row for row in rows}


def listeners(binary: Binary) -> list[dict[str, Any]]:
    """The hooks of Codex that listen, each with its group's matcher."""
    path = binary.directory / ".codex/hooks.json"
    document = json.loads(path.read_text()) if path.exists() else {"hooks": {}}
    return [
        {"matcher": group.get("matcher"), **hook}
        for group in document["hooks"].get("SessionStart", [])
        for hook in group["hooks"]
        if "chat listen codex" in hook["command"]
    ]


def files(binary: Binary, client: str) -> dict[str, str]:
    folder = binary.directory / FOLDERS[client]
    return {one.name: one.read_text() for one in folder.glob("*")}


def installed(binary: Binary) -> dict[str, bool]:
    return {
        "codex": bool(listeners(binary)),
        **{client: bool(files(binary, client)) for client in FOLDERS},
    }


def test_setup_adds_them_where_the_host_has_chats(
    binary: Binary, host: ChatHost, env: dict[str, str]
) -> None:
    rows = setup(binary, env, *EVERY, "--write")
    assert all("chat" not in row for row in rows.values())
    signed_in(binary, host)
    # Without --write it says where and changes nothing.
    rows = setup(binary, env, *EVERY)
    assert all(row["chat"]["written"] is False for row in rows.values())
    assert not any(installed(binary).values())
    rows = setup(binary, env, *EVERY, "--write")
    assert all(row["chat"]["applied"] is True for row in rows.values())
    assert "/hooks" in rows["codex"]["chat"]["trust_hint"]
    [hook] = listeners(binary)
    assert hook["async"] is True and hook["timeout"] > 86_400
    assert "startup" in hook["matcher"] and "compact" not in hook["matcher"]
    assert Path(hook["command"].split(" chat ")[0]).samefile(binary.executable)
    for client, names in (
        ("opencode", {"listener.js", "package.json", "server.js", "tui.js"}),
        ("pi", {"index.ts", "listener.js"}),
    ):
        found = files(binary, client)
        assert found.keys() == names
        assert "__NEOSIAN__" not in "".join(found.values())
        assert json.dumps(str(binary.executable)) in "".join(found.values())
    # The recording hooks stay, and a second setup asks for no new review: Codex
    # keeps an approval by a hook's place in the file.
    text = (binary.directory / ".codex/hooks.json").read_text()
    assert " record" in text
    rows = setup(binary, env, *EVERY, "--write")
    assert rows["codex"]["chat"]["trust_hint"] is None
    assert (binary.directory / ".codex/hooks.json").read_text() == text


def test_refresh_brings_them_to_this_release(
    binary: Binary, host: ChatHost, env: dict[str, str]
) -> None:
    signed_in(binary, host)
    setup(binary, env, *EVERY, "--write")
    shipped = {client: files(binary, client) for client in FOLDERS}
    [hook] = listeners(binary)
    for client, name in (("opencode", "tui.js"), ("pi", "index.ts")):
        path = binary.directory / FOLDERS[client] / name
        path.write_text(path.read_text() + "// older\n")
    path = binary.directory / ".codex/hooks.json"
    path.write_text(path.read_text().replace('"async": true', '"async": false'))
    result = run(binary, "setup", "--refresh", "--json", env=env)
    clients = {one["client"]: one for one in json.loads(result.stdout)["clients"]}
    for client in CLIENTS:
        parts = {part["kind"]: part["action"] for part in clients[client]["parts"]}
        assert parts["chat"] == "update", (client, parts)
    assert {client: files(binary, client) for client in FOLDERS} == shipped
    assert listeners(binary) == [hook]
    again = run(binary, "setup", "--refresh", "--json", env=env)
    results = [one["result"] for one in json.loads(again.stdout)["clients"]]
    assert results == ["current"] * len(results)


def test_turned_off_they_stay_off_until_turned_on(
    binary: Binary, host: ChatHost, env: dict[str, str]
) -> None:
    signed_in(binary, host)
    setup(binary, env, *EVERY, "--write")
    kept = binary.directory / FOLDERS["pi"] / "mine.txt"
    kept.write_text("kept")
    setup(binary, env, *EVERY, "--chat", "off", "--write")
    assert kept.read_text() == "kept"
    kept.unlink()
    assert not any(installed(binary).values())
    # The recording hooks and the tool stay.
    assert " record" in (binary.directory / ".codex/hooks.json").read_text()
    setup(binary, env, *EVERY, "--write")
    assert run(binary, "chat", "connect", env=env).returncode == 0
    assert run(binary, "setup", "--refresh", "--json", env=env).returncode == 0
    assert not any(installed(binary).values())
    setup(binary, env, *EVERY, "--chat", "on", "--write")
    assert all(installed(binary).values())
    setup(binary, env, *EVERY, "--write")
    assert all(installed(binary).values())


def test_connect_adds_them_where_neosian_is_registered(
    binary: Binary, host: ChatHost, env: dict[str, str]
) -> None:
    setup(binary, env, "--client", "codex", "--client", "pi", "--write")
    signed_in(binary, host)
    told = run(binary, "chat", "connect", env=env)
    assert told.returncode == 0 and "/hooks" in told.stderr
    assert installed(binary) == {"codex": True, "opencode": False, "pi": True}
    told = run(binary, "chat", "connect", env=env)
    assert (told.returncode, told.stderr) == (0, "")


def test_a_messages_only_account_adds_no_recording_hooks(
    binary: Binary, host: ChatHost, env: dict[str, str]
) -> None:
    host.plan = "messages"
    signed_in(binary, host)
    rows = setup(binary, env, *EVERY, "--write")
    assert all(row["hooks"] is None for row in rows.values())
    assert all(installed(binary).values())
    assert " record" not in (binary.directory / ".codex/hooks.json").read_text()
    run(binary, "setup", *EVERY, "--write", "--chat", "off", env=env)
    said = run(binary, "setup", *EVERY, "--write", "--chat", "on", env=env)
    assert "/hooks" in said.stdout


def test_hooks_that_cannot_be_read_are_left_alone(
    binary: Binary, host: ChatHost, env: dict[str, str]
) -> None:
    signed_in(binary, host)
    setup(binary, env, "--client", "codex", "--write")
    path = binary.directory / ".codex/hooks.json"
    path.write_text("not JSON")
    told = run(binary, "chat", "connect", env=env)
    assert told.returncode == 0 and "will be told" in told.stderr
    assert path.read_text() == "not JSON"
