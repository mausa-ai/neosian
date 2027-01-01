"""Remote control comes with a sign-in; `neosian remote on`, `off` and `status`."""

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
from tests.contract.remote_support import (
    RemoteHost,
    attached,
    is_private,
    public,
    remote_host,
    signed_in,
    switch,
)
from tests.contract.support import Binary
from tests.contract.test_machine_login import TRUST

pytestmark = pytest.mark.contract
PLUGIN = "neosian-remote@neosian-remote-local"


@pytest.fixture
def host(binary: Binary) -> Iterator[RemoteHost]:
    with remote_host() as found:
        assert signed_in(binary, found)["remote"]["on"] is True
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


def state(binary: Binary, env: dict[str, str] = TRUST) -> Any:
    return rows(remote(binary, "status", "--json", env=env))[0]["status"]


def test_a_sign_in_turns_it_on(
    binary: Binary, host: RemoteHost, claude: dict[str, str]
) -> None:
    assert host.here is not None
    assert (host.here["on"], host.here["passkey"]) == (True, "cA")
    assert host.here["signer"] == public(host.keys.signer)
    assert is_private(switch(binary))
    # An agent that is set up later has the plugin from then on.
    assert enabled(binary) is True
    bridge = json.loads((plugin(binary) / "plugin/bridge.json").read_text())
    assert bridge == {"neosian": str(binary.executable)}
    shipped = Path("assets/clients/claude-remote")
    for one in shipped.rglob("*"):
        if one.is_file():
            copy = plugin(binary) / "plugin" / one.relative_to(shipped)
            assert copy.read_text() == one.read_text()
    status = rows(remote(binary, "status", "--json", env=claude))[0]
    known = {"agents": ["claude-code"], "start": [], "url": host.url + "/page"}
    assert status == {"status": "on", **known}
    # The next sign-in finds the agents that are there, and has a switch of its own.
    number = host.here["number"]
    report = signed_in(binary, host, claude)["remote"]
    assert report == {"on": True, "agents": ["claude-code"], "failed": []}
    assert host.here["number"] != number
    (binary.directory / "fails").touch()
    report = signed_in(binary, host, claude)["remote"]
    assert report == {"on": True, "agents": [], "failed": ["claude-code"]}


def test_a_sign_in_prepares_the_agents_that_are_there(
    binary: Binary, host: RemoteHost
) -> None:
    place = binary.directory / ".pi/agent/extensions/neosian-remote"
    place.parents[1].mkdir(parents=True)
    setup = run(binary, "setup", "--client", "pi", "--write", "--json", env=TRUST)
    assert setup.returncode == 0, setup.stderr
    assert place.exists()
    assert run(binary, "logout", env=TRUST).returncode == 0
    assert not place.exists() and not switch(binary).exists()
    host.issued_token = "another-credential"
    host.tokens = (host.issued_token,)
    report = signed_in(binary, host)["remote"]
    assert report == {"on": True, "agents": ["pi"], "failed": []}
    assert place.exists()


def test_the_person_leaves_it_off_on_the_page(binary: Binary) -> None:
    with remote_host() as host:
        host.wants = False
        assert signed_in(binary, host)["remote"]["on"] is False
        assert host.here is not None and host.here["on"] is False
        assert state(binary) == "off"
        number = host.here["number"]
        # The computer knows their passkey, so nobody is asked any more.
        assert [one["event"] for one in rows(remote(binary, "on", "--json"))] == ["on"]
        assert host.here["on"] is True and host.here["number"] != number
        assert "on, at " + host.url + "/page" in remote(binary, "status").stdout


def asking(binary: Binary) -> tuple[Any, str]:
    waits = subprocess.Popen(
        [str(binary.executable), "remote", "on", "--json"],
        env={**binary.environment(), **TRUST},
        stdout=subprocess.PIPE,
        text=True,
    )
    assert waits.stdout is not None
    asked = json.loads(waits.stdout.readline())
    assert asked.pop("event") == "approve"
    return waits, asked.pop("url")


def test_a_computer_that_has_no_key_yet_asks_in_the_browser(binary: Binary) -> None:
    with remote_host() as host:
        # Signed in with a page from before, or a person who had no passkey.
        host.wants = None
        assert "remote" not in signed_in(binary, host)
        assert state(binary) == "off"
        never = remote(binary, "status").stdout
        assert "does not know your passkey yet" in never
        waits, link = asking(binary)
        try:
            page, fragment = link.split("#k=")
            assert page == host.url + "/approve"
            key, proof, _ = fragment.split(".")
            host.wants = True
            # What another computer of the person could seal: the proof is in their
            # roster, the word of this one link is not.
            host.allow(f"{page}#k={key}.{proof}.{'A' * 43}")
            with pytest.raises(subprocess.TimeoutExpired):
                waits.wait(5)
            assert not switch(binary).exists()
            host.allow(link)
            assert waits.wait(20) == 0
        finally:
            waits.kill()
            waits.wait()
        assert host.here is not None and host.here["on"] is True
        assert state(binary) == "on"
        waits.stdout.close()


def test_off_and_on_again_is_said_to_the_host(
    binary: Binary, host: RemoteHost, claude: dict[str, str]
) -> None:
    off = rows(remote(binary, "off", "--json", env=claude))[0]
    assert off == {"event": "off", "host_told": True}
    assert host.here is not None and host.here["on"] is False
    # Through the plugin it can be turned on again from the web app.
    assert enabled(binary) is True
    assert state(binary, claude) == "off"
    assert "Remote control is off" in remote(binary, "off", env=claude).stdout
    on = rows(remote(binary, "on", "--json", env=claude))[0]
    page = host.url + "/page"
    assert on == {"event": "on", "agents": ["claude-code"], "start": [], "url": page}
    words = remote(binary, "on", env=claude)
    assert "Claude Code sessions you open from now on" in words.stdout
    assert host.here["on"] is True


def test_what_the_person_did_in_the_web_app_since_counts(
    binary: Binary, host: RemoteHost
) -> None:
    host.since = False
    assert state(binary) == "off"
    assert host.here is not None and host.here["on"] is False
    assert "\non = false" in switch(binary).read_text()
    # Only their passkey turns it on here, and that comes to an open session.
    host.since = True
    assert state(binary) == "on"
    assert "\non = false" in switch(binary).read_text()


@pytest.mark.usefixtures("host")
def test_refreshing_renews_it_and_leaves_it_off(
    binary: Binary, claude: dict[str, str]
) -> None:
    def refreshed() -> dict[str, str]:
        result = run(binary, "setup", "--refresh", "--json", env=claude)
        assert result.returncode == 0, (result.stdout, result.stderr)
        parts = json.loads(result.stdout)["clients"][0]["parts"]
        return {part["kind"]: part["action"] for part in parts}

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
    setup = ("setup", "--client", "claude-code", "--write", "--json")
    assert run(binary, *setup, env=claude).returncode == 0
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


@pytest.mark.usefixtures("host")
@pytest.mark.parametrize("client", FILES)
def test_a_client_with_files_has_them_until_the_sign_out(
    binary: Binary, client: str
) -> None:
    where, files = FILES[client]
    place = binary.directory / where
    place.parents[1].mkdir(parents=True)
    # An agent that neosian is not set up in is left alone.
    assert rows(remote(binary, "on", "--json"))[-1]["agents"] == []
    assert not place.exists()
    setup = run(binary, "setup", "--client", client, "--write", "--json", env=TRUST)
    assert setup.returncode == 0, setup.stderr
    assert json.loads(setup.stdout)["clients"][0]["remote"]["applied"] is True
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
    assert run(binary, "logout", env=TRUST).returncode == 0
    assert [one.name for one in place.iterdir()] == ["notes.md"]
    assert "remote" not in refreshed()


def test_off_holds_here_when_the_host_does_not_answer(
    binary: Binary, host: RemoteHost
) -> None:
    nowhere = {**TRUST, "HTTPS_PROXY": "http://127.0.0.1:9"}
    off = remote(binary, "off", env=nowhere)
    assert off.returncode == 0, off.stderr
    assert "could not be told" in off.stderr
    assert "off for this computer" in off.stdout
    alone = remote(binary, "status", env=nowhere)
    assert "could not be reached" in alone.stderr
    assert alone.stdout == "Remote control: off\n"
    assert host.here is not None and host.here["on"] is True
    # The host hears it from the next session.
    with attached(binary, host) as session:
        assert session.stands()["on"] is False
    on = remote(binary, "on", env=nowhere)
    assert (on.returncode, "could not be told" in on.stderr) == (0, True)
    assert "\non = true" in switch(binary).read_text()


def test_what_an_earlier_neosian_let_on_is_off(
    binary: Binary, host: RemoteHost
) -> None:
    now = switch(binary).read_text().splitlines()
    credential = next(line for line in now if line.startswith("credential"))
    switch(binary).write_text(f"remote_format = 1\n{credential}\n")
    assert state(binary) == "off"
    with attached(binary, host) as session:
        assert "cannot be directed yet" in session.line()["reason"]


def test_an_account_without_it_says_so(binary: Binary) -> None:
    with remote_host() as host:
        host.plan = "messages"
        assert "remote" not in signed_in(binary, host) or host.here is None
        assert "messages only" in rows(remote(binary, "on", "--json"), 1)[0]["hint"]
        assert not switch(binary).exists()


def test_a_host_from_before_it_says_so(binary: Binary) -> None:
    with remote_host() as older:
        older.offers = False
        assert "remote" not in signed_in(binary, older)
        assert not switch(binary).exists()
        assert "no remote control" in remote(binary, "on").stderr
        # The host has it since: the login needs no renewal.
        older.offers = True
        waits, link = asking(binary)
        older.allow(link)
        assert waits.wait(20) == 0
        waits.stdout.close()


def test_another_sign_in_and_a_sign_out_turn_it_off(
    binary: Binary, host: RemoteHost
) -> None:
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
        assert "cannot be directed yet" in session.line()["reason"]


def test_no_command_sends_a_prompt(binary: Binary) -> None:
    text = run(binary, "remote", "--help").stdout
    listed = text.split("Commands:")[1].split("Options:")[0].split("\n")
    names = [line.split()[0] for line in listed if line.strip()]
    # What starts an agent starts its terminal, for its person to write in.
    started = [] if os.name == "nt" else ["codex", "muse", "vibe", "agy"]
    assert names == ["on", "off", "status", *started]
    for word in ("prompt", "send", "answer", "allow"):
        assert run(binary, "remote", word, "x").returncode == 2


def test_what_a_question_waits_on_says_nothing_and_ends(binary: Binary) -> None:
    done = run(binary, "remote", "hold", stdin="anything\n" * 1000)
    assert (done.returncode, done.stdout, done.stderr) == (0, "", "")
