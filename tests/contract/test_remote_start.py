"""`neosian remote codex` and `muse`: a terminal that its person's page reaches too."""

from __future__ import annotations

import hashlib
import json
import os
import signal
import subprocess
import tempfile
import time
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path
from typing import Any

import pytest

from tests.contract import codex_double, muse_double
from tests.contract.chat_crypto import b64
from tests.contract.profile_support import run
from tests.contract.remote_support import (
    RemoteHost,
    Session,
    remote_host,
    signed_in,
    switch,
)
from tests.contract.support import Binary
from tests.contract.test_machine_login import TRUST

pytestmark = pytest.mark.skipif(os.name == "nt", reason="needs a socket file")


@pytest.fixture
def host(binary: Binary) -> Iterator[RemoteHost]:
    with remote_host() as found:
        assert signed_in(binary, found)["remote"]["on"] is True
        yield found


@pytest.fixture
def env(binary: Binary) -> Iterator[dict[str, str]]:
    commands = binary.directory / "commands"
    commands.mkdir()
    codex_double.install(commands)
    # A socket's path has room for about a hundred characters.
    with tempfile.TemporaryDirectory(dir="/tmp") as short:
        yield {**TRUST, "PATH": str(commands), "TMPDIR": short}


@pytest.fixture
def muse(binary: Binary) -> dict[str, str]:
    commands = binary.directory / "commands"
    commands.mkdir()
    muse_double.install(commands)
    old = muse_double.row("old", "theirs")
    muse_double.write(binary.directory / "sessions", [old])
    return {**TRUST, "PATH": str(commands)}


def note(binary: Binary, name: str) -> dict[str, Any]:
    until = time.monotonic() + 15
    while not (binary.directory / name).exists():
        assert time.monotonic() < until, name
        time.sleep(0.05)
    found: dict[str, Any] = json.loads((binary.directory / name).read_text())
    return found


def gone(pid: int) -> bool:
    until = time.monotonic() + 10
    while time.monotonic() < until:
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return True
        time.sleep(0.05)
    return False


@contextmanager
def started(
    binary: Binary, env: dict[str, str], *args: str, agent: str = "codex"
) -> Iterator[subprocess.Popen[str]]:
    process = subprocess.Popen(
        [str(binary.executable), "remote", agent, *args],
        cwd=binary.directory,
        env={**binary.environment(), **env},
        stdin=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
    )
    try:
        yield process
    finally:
        (binary.directory / "leave").touch()
        process.wait(15)


class Page(Session):
    """A page that reads on until something of a kind comes."""

    known: str | None = None
    after = 0
    shown = ""

    def of_kind(self, kind: str) -> dict[str, Any]:
        while True:
            found = self.read(self.known, self.after)
            self.known = found["run"]
            for self.shown in found["events"]:
                self.after += 1
                event: dict[str, Any] = json.loads(self.shown)
                if event["kind"] == kind:
                    return event

    def prompts(self, name: str, text: str) -> None:
        self.page(**self.command("prompt", json.dumps({"text": text}), name=name))

    def answers(self, allow: bool) -> None:
        """To the question it shows."""
        ask, of = json.loads(self.shown)["id"], hashlib.sha256(self.shown.encode())
        body = json.dumps({"ask": ask, "of": b64(of.digest()), "allow": allow})
        self.page(**self.command("answer", body))


def test_the_page_directs_a_session_of_the_terminal(
    binary: Binary, host: RemoteHost, env: dict[str, str]
) -> None:
    with started(binary, env, "--model", "luna", "resume") as process:
        page = Page(process, host)
        terminal = note(binary, "terminal")
        assert terminal["args"][2:] == ["--model", "luna", "resume"]
        assert terminal["mode"] == 0o700
        hello = page.opened()
        assert hello["agent"] == "codex"
        assert json.loads(hello["about"])["folder"] == "shop"
        page.prompts("p1", "Clean up")
        said = page.of_kind("said")
        assert (said["id"], said["text"], said["from"]) == ("p1", "Clean up", "remote")
        ask = page.of_kind("ask")
        assert (ask["tool"], ask["detail"]) == ("Shell", "rm x")
        page.answers(False)
        assert json.loads(page.of_kind("text")["add"]) == {"decision": "decline"}
        page.of_kind("end")
        (binary.directory / "leave").touch()
        assert process.wait(15) == 7
    assert process.stderr is not None
    assert host.url + "/page" in process.stderr.read()
    server = note(binary, "server")
    # Notices of messages go to sessions that are recorded as a window's.
    assert server["window"] == "codex-tui"
    assert gone(server["pid"])
    assert not Path(terminal["folder"]).exists()


@pytest.mark.usefixtures("host")
@pytest.mark.parametrize("how", [signal.SIGTERM, signal.SIGHUP])
def test_nothing_stays_when_the_command_is_ended(
    binary: Binary, env: dict[str, str], how: signal.Signals
) -> None:
    with started(binary, env) as process:
        terminal = note(binary, "terminal")
        process.send_signal(how)
        assert process.wait(15) == 128 + signal.SIGTERM
        assert gone(terminal["pid"])
        assert gone(note(binary, "server")["pid"])
        assert not Path(terminal["folder"]).exists()


def test_the_terminal_goes_on_without_remote_control(
    binary: Binary, host: RemoteHost, env: dict[str, str]
) -> None:
    with started(binary, env) as process:
        page = Page(process, host)
        page.opened()
        assert run(binary, "remote", "off", env=env).returncode == 0
        assert page.stands()["on"] is False
        assert process.poll() is None
        assert run(binary, "remote", "on", env=env).returncode == 0
        page.opened()


def test_started_while_it_is_off_it_waits_for_the_person(
    binary: Binary, host: RemoteHost, env: dict[str, str]
) -> None:
    assert run(binary, "remote", "off", env=env).returncode == 0
    with started(binary, env) as process:
        page = Page(process, host)
        assert page.stands()["on"] is False
        page.page(**host.keys.yes(page.here["number"]))
        assert page.opened()["agent"] == "codex"
    assert process.stderr is not None
    assert "Remote control is off. Turn it on" in process.stderr.read()


@pytest.mark.usefixtures("host")
def test_a_person_learns_how_to_start_it(binary: Binary, env: dict[str, str]) -> None:
    line = "Start Codex with neosian remote codex to direct that session too."
    for command in ("on", "status"):
        result = run(binary, "remote", command, env=env)
        assert result.stdout.splitlines()[1:] == [line]
        assert "/page" in result.stdout
        found = json.loads(run(binary, "remote", command, "--json", env=env).stdout)
        assert (found["agents"], found["start"]) == ([], ["codex"])
        bare = {**env, "PATH": "/nowhere"}
        assert line not in run(binary, "remote", command, env=bare).stdout


@pytest.mark.usefixtures("host")
def test_what_is_missing_is_said_before_anything_starts(
    binary: Binary, env: dict[str, str]
) -> None:
    (binary.directory / "fails").touch()
    result = run(binary, "remote", "codex", env=env)
    assert (result.returncode, result.stdout) == (1, "")
    assert "Codex could not be started" in result.stderr
    assert "error: out of order" in result.stderr
    assert list(Path(env["TMPDIR"]).iterdir()) == []

    result = run(binary, "remote", "codex", env={**env, "PATH": "/nowhere"})
    assert result.returncode == 1
    assert "Codex is not installed here" in result.stderr

    switch(binary).unlink()
    result = run(binary, "remote", "codex", env=env)
    assert result.returncode == 1
    assert "cannot be directed yet" in result.stderr
    assert not (binary.directory / "terminal").exists()


def test_the_page_follows_what_the_terminal_of_muse_shows(
    binary: Binary, host: RemoteHost, muse: dict[str, str]
) -> None:
    sessions = binary.directory / "sessions"
    old = json.loads(sessions.read_text())
    with started(binary, muse, "--model", "spark", agent="muse") as process:
        page = Page(process, host)
        hello = page.opened()
        assert hello["agent"] == "muse-code"
        assert json.loads(hello["about"])["folder"] == "shop"
        terminal = note(binary, "terminal")
        assert (terminal["args"], terminal["window"]) == (["--model", "spark"], "1")
        page.prompts("p1", "Clean up")
        said = page.of_kind("said")
        assert (said["id"], said["from"]) == ("p1", "remote")
        ask = page.of_kind("ask")
        assert (ask["tool"], ask["detail"]) == ("bash", "touch x && ls")
        page.answers(True)
        assert page.of_kind("answered")["by"] == "remote"
        assert page.of_kind("text")["add"] == "Done."
        page.of_kind("end")

        # One that another terminal opens is not this one's; one of this terminal is.
        mine, theirs = muse_double.row("one", "mine"), muse_double.row("two", "theirs")
        muse_double.write(sessions, [*old, mine, theirs])
        time.sleep(1)
        new = muse_double.row("three", "mine", workspaceLabel="else")
        muse_double.write(sessions, [*old, mine, theirs, new])
        while page.told()["type"] != "hello":
            pass
        (binary.directory / "leave").touch()
        assert process.wait(15) == 7
    for name in ("bridge-one", "bridge-three"):
        assert gone(note(binary, name)["pid"])
    assert not (binary.directory / "bridge-two").exists()
    assert list((binary.home / "login/remote-muse").iterdir()) == []


@pytest.mark.usefixtures("host")
def test_a_muse_that_names_no_sessions_is_not_started(
    binary: Binary, muse: dict[str, str]
) -> None:
    shown = run(binary, "remote", "status", env=muse).stdout
    assert "Start Muse Code with neosian remote muse to direct" in shown
    (binary.directory / "fails").touch()
    result = run(binary, "remote", "muse", env=muse)
    assert (result.returncode, result.stdout) == (1, "")
    assert "Muse Code could not be started" in result.stderr
    assert "1.5.5" in result.stderr
    assert not (binary.directory / "terminal").exists()
