"""`neosian remote codex`: a terminal that its person's page reaches too."""

from __future__ import annotations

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

from tests.contract import codex_double
from tests.contract.chat_support import login_unasked
from tests.contract.profile_support import run
from tests.contract.remote_support import RemoteHost, Session, remote_host
from tests.contract.support import Binary
from tests.contract.test_machine_login import TRUST

pytestmark = pytest.mark.skipif(os.name == "nt", reason="needs a socket file")


@pytest.fixture
def host(binary: Binary) -> Iterator[RemoteHost]:
    with remote_host() as found:
        found.person = "allowed"
        login_unasked(binary, found)
        result = run(binary, "remote", "on", env=TRUST)
        assert result.returncode == 0, (result.stdout, result.stderr)
        yield found


@pytest.fixture
def env(binary: Binary) -> Iterator[dict[str, str]]:
    commands = binary.directory / "commands"
    commands.mkdir()
    codex_double.install(commands)
    # A socket's path has room for about a hundred characters.
    with tempfile.TemporaryDirectory(dir="/tmp") as short:
        yield {**TRUST, "PATH": str(commands), "TMPDIR": short}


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
    binary: Binary, env: dict[str, str], *args: str
) -> Iterator[subprocess.Popen[str]]:
    process = subprocess.Popen(
        [str(binary.executable), "remote", "codex", *args],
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

    run: str | None = None
    after = 0

    def of_kind(self, kind: str) -> dict[str, Any]:
        while True:
            found = self.read(self.run, self.after)
            self.run = found["run"]
            for text in found["events"]:
                self.after += 1
                event: dict[str, Any] = json.loads(text)
                if event["kind"] == kind:
                    return event


def test_the_page_directs_a_session_of_the_terminal(
    binary: Binary, host: RemoteHost, env: dict[str, str]
) -> None:
    with started(binary, env, "--model", "luna", "resume") as process:
        page = Page(process, host)
        terminal = note(binary, "terminal")
        assert terminal["args"][2:] == ["--model", "luna", "resume"]
        assert terminal["mode"] == 0o700
        hello = page.told()
        assert (hello["type"], hello["agent"]) == ("hello", "codex")
        assert json.loads(hello["about"])["folder"] == "shop"
        page.page(type="ready")
        body = json.dumps({"text": "Clean up"})
        page.page(type="prompt", id="p1", body=body)
        said = page.of_kind("said")
        assert (said["id"], said["text"], said["from"]) == ("p1", "Clean up", "remote")
        ask = page.of_kind("ask")
        assert (ask["tool"], ask["detail"]) == ("Shell", "rm x")
        body = json.dumps({"ask": ask["id"], "allow": False})
        page.page(type="answer", body=body)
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
        page.told()
        page.page(type="ready")
        assert run(binary, "remote", "off", env=env).returncode == 0
        while page.told()["type"] != "closed":
            pass
        time.sleep(1)
        assert process.poll() is None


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

    assert run(binary, "remote", "off", env=env).returncode == 0
    result = run(binary, "remote", "codex", env=env)
    assert result.returncode == 1
    assert "Remote control is off on this computer" in result.stderr
    assert not (binary.directory / "terminal").exists()
