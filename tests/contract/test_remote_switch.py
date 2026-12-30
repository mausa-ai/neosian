"""`neosian remote on`, `off` and `status`: both sides turn it on, one turns it off."""

from __future__ import annotations

import json
import os
import subprocess
import sys
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

from tests.contract.chat_support import login_unasked
from tests.contract.profile_support import run
from tests.contract.remote_support import RemoteHost, attached, remote_host, switch
from tests.contract.support import Binary
from tests.contract.test_machine_login import TRUST

pytestmark = pytest.mark.contract
PLUGIN = "neosian-remote@neosian-remote-local"


@pytest.fixture
def host(binary: Binary) -> Iterator[RemoteHost]:
    with remote_host() as found:
        login_unasked(binary, found)
        yield found


@pytest.fixture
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
if (home / "fails").exists():
    sys.exit("out of order")
def edit(path, change):
    doc = json.loads(path.read_text()) if path.exists() else {{}}
    change(doc)
    path.write_text(json.dumps(doc))
settings = home / ".claude/settings.json"
if args[:2] == ["plugin", "install"]:
    edit(settings, lambda d: d.setdefault("enabledPlugins", {{}}).update({{args[2]: True}}))
if args[:2] == ["plugin", "uninstall"]:
    edit(settings, lambda d: d["enabledPlugins"].pop(args[2]))
if args[:2] == ["mcp", "add-json"]:
    edit(home / ".claude.json",
         lambda d: d.setdefault("mcpServers", {{}}).update({{args[4]: json.loads(args[5])}}))
""")
    script.chmod(0o700)
    env = {**TRUST, "PATH": str(commands)}
    setup = ("setup", "--client", "claude-code", "--write", "--json")
    assert run(binary, *setup, env=env).returncode == 0
    return env


def remote(binary: Binary, *args: str, env: dict[str, str] = TRUST) -> Any:
    return run(binary, "remote", *args, env=env)


def rows(result: Any, code: int = 0) -> list[dict[str, Any]]:
    assert result.returncode == code, (result.stdout, result.stderr)
    return [json.loads(line) for line in result.stdout.splitlines()]


def plugin(binary: Binary) -> Path:
    return Path(binary.directory / ".claude/neosian-remote")


def enabled(binary: Binary) -> Any:
    settings = json.loads((binary.directory / ".claude/settings.json").read_text())
    return settings.get("enabledPlugins", {}).get(PLUGIN)


def test_it_is_on_once_the_person_allowed_it(
    binary: Binary, host: RemoteHost, claude: dict[str, str]
) -> None:
    assert rows(remote(binary, "status", "--json"))[0]["status"] == "off"
    assert not plugin(binary).exists()
    host.person = "allowed"
    asked, on = rows(remote(binary, "on", "--json", env=claude))
    page = host.url + "/page"
    assert asked == {"event": "approve", "url": page, "code": "4821"}
    assert on == {"event": "on", "agents": ["claude-code"], "start": [], "url": page}
    assert enabled(binary) is True
    bridge = json.loads((plugin(binary) / "plugin/bridge.json").read_text())
    assert bridge == {"neosian": str(binary.executable)}
    shipped = Path("assets/clients/claude-remote")
    for one in shipped.rglob("*"):
        if one.is_file():
            copy = plugin(binary) / "plugin" / one.relative_to(shipped)
            assert copy.read_text() == one.read_text()
    status = rows(remote(binary, "status", "--json", env=claude))[0]
    known = {"agents": ["claude-code"], "start": [], "url": page}
    assert status == {"status": "on", **known}
    # Again asks nobody.
    assert [one["event"] for one in rows(remote(binary, "on", "--json", env=claude))]
    words = remote(binary, "on", env=claude)
    assert "Claude Code sessions you open from now on" in words.stdout


def test_a_person_sees_the_code_and_the_page(binary: Binary, host: RemoteHost) -> None:
    host.person = "allowed"
    bare = {**TRUST, "PATH": "/nowhere"}
    shown = remote(binary, "on", env=bare)
    assert "this code: 4821" in shown.stderr and host.url + "/page" in shown.stderr
    assert "no agent here can be directed yet" in shown.stdout
    assert (
        "No agent here can be directed yet" in remote(binary, "status", env=bare).stdout
    )


def test_refused_or_replaced_it_stays_off(binary: Binary, host: RemoteHost) -> None:
    host.person = "off"
    refused = remote(binary, "on", "--json")
    assert "not allowed" in rows(refused, 1)[1]["hint"]
    # Somebody else asked meanwhile: what the person allows then is not this one.
    host.person = None
    with attached(binary, host) as session:
        assert session.line()["event"] == "stopped"
    host.codes = ["1111"]
    original = host.reply

    def replaced(*args: Any, **kw: Any) -> tuple[int, dict[str, Any]]:
        code, body = original(*args, **kw)
        if args[0] == "/remote/machine" and host.seen[-1][0] == "GET":
            body["code"] = "2222"
        return code, body

    host.reply = replaced  # type: ignore[method-assign]
    newer = remote(binary, "on", "--json")
    assert "Another request" in rows(newer, 1)[1]["hint"]
    assert not switch(binary).exists()


def test_off_takes_everything_out_again(
    binary: Binary, host: RemoteHost, claude: dict[str, str]
) -> None:
    host.person = "allowed"
    rows(remote(binary, "on", "--json", env=claude))
    off = rows(remote(binary, "off", "--json", env=claude))[0]
    assert off == {"event": "off", "host_told": True, "removed": True}
    assert (host.state, enabled(binary)) == ("off", None)
    assert not plugin(binary).exists()
    log = (binary.directory / "commands.jsonl").read_text().splitlines()
    assert [json.loads(line)[:3] for line in log[-2:]] == [
        ["plugin", "uninstall", PLUGIN],
        ["plugin", "marketplace", "remove"],
    ]
    assert rows(remote(binary, "off", "--json", env=claude))[0]["removed"] is True


def test_refreshing_renews_it_and_never_adds_it(
    binary: Binary, host: RemoteHost, claude: dict[str, str]
) -> None:
    def refreshed() -> dict[str, str]:
        result = run(binary, "setup", "--refresh", "--json", env=claude)
        assert result.returncode == 0, (result.stdout, result.stderr)
        parts = json.loads(result.stdout)["clients"][0]["parts"]
        return {part["kind"]: part["action"] for part in parts}

    assert "remote" not in refreshed() and not plugin(binary).exists()
    host.person = "allowed"
    rows(remote(binary, "on", "--json", env=claude))
    script = plugin(binary) / "plugin/hooks/register.js"
    shipped = script.read_text()
    script.write_text("// older")
    assert refreshed()["remote"] == "update"
    assert script.read_text() == shipped
    # A person who turned it off in Claude Code keeps it off.
    settings = binary.directory / ".claude/settings.json"
    document = json.loads(settings.read_text())
    document["enabledPlugins"][PLUGIN] = False
    settings.write_text(json.dumps(document))
    script.write_text("// older")
    assert refreshed()["remote"] != "update"
    assert (enabled(binary), script.read_text()) == (False, "// older")


FILES = {
    "opencode": (
        ".config/opencode/plugins/neosian-remote",
        {
            "attached.js": "remote/attached.js",
            "package.json": "opencode-remote/package.json",
            "server.js": "opencode-remote/server.js",
            "tui.js": "opencode-remote/tui.js",
        },
    ),
    "pi": (
        ".pi/agent/extensions/neosian-remote",
        {"attached.js": "remote/attached.js", "index.ts": "pi-remote.ts"},
    ),
}


@pytest.mark.parametrize("client", FILES)
def test_a_client_with_files_has_them_while_it_is_on(
    binary: Binary, host: RemoteHost, client: str
) -> None:
    where, files = FILES[client]
    place = binary.directory / where
    place.parents[1].mkdir(parents=True)
    # An agent that neosian is not set up in is left alone.
    host.person = "allowed"
    assert rows(remote(binary, "on", "--json"))[-1]["agents"] == []
    assert not place.exists()
    setup = run(binary, "setup", "--client", client, "--write", "--json", env=TRUST)
    assert setup.returncode == 0, setup.stderr
    assert not place.exists()
    assert rows(remote(binary, "on", "--json"))[-1]["agents"] == [client]
    assert {one.name for one in place.iterdir()} == set(files)
    for name, source in files.items():
        shipped = (Path("assets/clients") / source).read_text()
        started = json.dumps(str(binary.executable))
        assert (place / name).read_text() == shipped.replace("__NEOSIAN__", started)
    assert rows(remote(binary, "status", "--json"))[0]["agents"] == [client]

    def refreshed() -> dict[str, str]:
        result = run(binary, "setup", "--refresh", "--json", env=TRUST)
        assert result.returncode == 0, (result.stdout, result.stderr)
        parts = json.loads(result.stdout)["clients"][0]["parts"]
        return {part["kind"]: part["action"] for part in parts}

    assert refreshed()["remote"] != "update"
    (place / "attached.js").write_text("// older")
    assert refreshed()["remote"] == "update"
    assert (place / "attached.js").read_text() != "// older"
    # What the person put beside it stays theirs.
    (place / "notes.md").write_text("mine")
    assert rows(remote(binary, "off", "--json"))[0]["removed"] is True
    assert [one.name for one in place.iterdir()] == ["notes.md"]
    assert "remote" not in refreshed()


def test_off_holds_here_when_the_host_or_claude_does_not_answer(
    binary: Binary, host: RemoteHost, claude: dict[str, str]
) -> None:
    host.person = "allowed"
    rows(remote(binary, "on", "--json", env=claude))
    (binary.directory / "fails").touch()
    nowhere = {**claude, "HTTPS_PROXY": "http://127.0.0.1:9"}
    off = remote(binary, "off", env=nowhere)
    assert off.returncode == 1
    assert "could not be told" in off.stderr and "out of order" in off.stderr
    assert "off for this computer" in off.stdout
    assert host.state == "allowed"
    with attached(binary, host) as session:
        assert "off on this computer" in session.line()["reason"]
    status = remote(binary, "status")
    assert "off on this computer" in status.stdout
    alone = remote(binary, "status", env=nowhere)
    assert (alone.returncode, "nothing gets through" in alone.stderr) == (1, True)
    # The host still has the person's click, and it does not count any more.
    host.person = None
    waits = subprocess.Popen(
        [str(binary.executable), "remote", "on", "--json"],
        env={**binary.environment(), **claude},
        stdout=subprocess.PIPE,
        text=True,
    )
    assert waits.stdout is not None
    asked = json.loads(waits.stdout.readline())
    assert (asked["event"], asked["code"]) == ("approve", host.code)
    assert not switch(binary).exists()
    waits.kill()
    waits.wait()
    waits.stdout.close()


def test_an_account_without_it_says_so(binary: Binary, host: RemoteHost) -> None:
    host.plan = "messages"
    assert "messages only" in rows(remote(binary, "on", "--json"), 1)[0]["hint"]
    assert not switch(binary).exists()


def test_a_host_from_before_it_says_so(binary: Binary) -> None:
    with remote_host() as older:
        older.offers = False
        login_unasked(binary, older)
        assert "no remote control" in remote(binary, "on").stderr
        # The host has it since: the login needs no renewal.
        older.offers, older.person = True, "allowed"
        assert remote(binary, "on").returncode == 0


def test_another_sign_in_and_a_sign_out_turn_it_off(
    binary: Binary, host: RemoteHost
) -> None:
    host.person = "allowed"
    assert remote(binary, "on").returncode == 0
    kept = switch(binary).read_text()
    assert run(binary, "logout", env=TRUST).returncode == 0
    assert not switch(binary).exists()
    # Put back by hand, it is still that of the earlier sign-in.
    host.issued_token = "another-credential"
    host.tokens = (host.issued_token,)
    login_unasked(binary, host)
    switch(binary).write_text(kept)
    switch(binary).chmod(0o600)
    with attached(binary, host) as session:
        assert "off on this computer" in session.line()["reason"]


def test_no_command_sends_a_prompt(binary: Binary) -> None:
    text = run(binary, "remote", "--help").stdout
    listed = text.split("Commands:")[1].split("Options:")[0].split("\n")
    names = [line.split()[0] for line in listed if line.strip()]
    # What starts an agent starts its terminal, for its person to write in.
    started = [] if os.name == "nt" else ["codex", "muse"]
    assert names == ["on", "off", "status", *started]
    for word in ("prompt", "send", "answer", "allow"):
        assert run(binary, "remote", word, "x").returncode == 2


def test_what_a_question_waits_on_says_nothing_and_ends(binary: Binary) -> None:
    done = run(binary, "remote", "hold", stdin="anything\n" * 1000)
    assert (done.returncode, done.stdout, done.stderr) == (0, "", "")
