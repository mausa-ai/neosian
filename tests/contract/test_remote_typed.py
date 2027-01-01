"""`neosian remote vibe` and `agy`: the program in its person's window, which neosian
types into for the person's page."""

from __future__ import annotations

import fcntl
import hashlib
import json
import os
import pty
import struct
import subprocess
import tempfile
import termios
import threading
import time
from collections.abc import Iterator
from contextlib import contextmanager
from typing import Any

import pytest

from tests.contract import typed_double
from tests.contract.chat_crypto import b64
from tests.contract.remote_support import RemoteHost, Session, remote_host, signed_in
from tests.contract.support import Binary
from tests.contract.test_machine_login import TRUST

pytestmark = pytest.mark.skipif(os.name == "nt", reason="needs a terminal of Unix")

COMMAND = "sleep 20 && echo one"


class Window:
    """What the person sees, and their keys."""

    def __init__(self, process: subprocess.Popen[bytes], line: int) -> None:
        self.process = process
        self.line = line
        self.seen = b""
        self.reader = threading.Thread(target=self.reads, daemon=True)
        self.reader.start()

    def reads(self) -> None:
        while True:
            try:
                given = os.read(self.line, 65536)
            except OSError:
                return
            if not given:
                return
            self.seen += given

    def shows(self, text: str) -> None:
        until = time.monotonic() + 15
        while text.encode() not in self.seen:
            assert time.monotonic() < until, self.seen[-2000:]
            time.sleep(0.02)

    def types(self, keys: str) -> None:
        os.write(self.line, keys.encode())


@contextmanager
def started(
    binary: Binary, short: str, kind: str, *args: str, rows: int = 40
) -> Iterator[Window]:
    commands = binary.directory / "commands"
    commands.mkdir(exist_ok=True)
    typed_double.install(commands, kind)
    env = {**binary.environment(), **TRUST, "PATH": f"{commands}:/usr/bin:/bin"}
    ours, theirs = pty.openpty()
    fcntl.ioctl(theirs, termios.TIOCSWINSZ, struct.pack("HHHH", rows, 100, 0, 0))
    process = subprocess.Popen(
        [str(binary.executable), "remote", kind, *args],
        cwd=binary.directory,
        env={**env, "TMPDIR": short, "TERM": "xterm-256color"},
        stdin=theirs,
        stdout=theirs,
        stderr=theirs,
        start_new_session=True,
        preexec_fn=lambda: fcntl.ioctl(0, termios.TIOCSCTTY, 0) and None,
    )
    os.close(theirs)
    window = Window(process, ours)
    try:
        yield window
    finally:
        if process.poll() is None:
            process.kill()
        process.wait(15)
        window.reader.join(5)
        os.close(ours)


@pytest.fixture
def host(binary: Binary) -> Iterator[RemoteHost]:
    with remote_host() as found:
        assert signed_in(binary, found)["remote"]["on"] is True
        yield found


@pytest.fixture
def short() -> Iterator[str]:
    # A socket's path has room for about a hundred characters.
    with tempfile.TemporaryDirectory(dir="/tmp") as found:
        yield found


class Page(Session):
    """A page that reads on until something of a kind comes."""

    def __init__(self, host: RemoteHost) -> None:
        super().__init__(None, host)  # type: ignore[arg-type]
        self.known: str | None = None
        self.after = 0
        self.all: list[dict[str, Any]] = []
        self.texts: dict[str, str] = {}

    def of_kind(self, kind: str, **rest: Any) -> dict[str, Any]:
        while True:
            while self.all:
                event = self.all.pop(0)
                if event["kind"] == kind and rest.items() <= event.items():
                    return event
            found = self.read(self.known, self.after)
            self.known, self.after = found["run"], found["after"]
            for text in found["events"]:
                self.after += 1
                event = json.loads(text)
                self.texts[str(event.get("id"))] = text
                self.all.append(event)

    def prompts(self, name: str, text: str) -> None:
        self.page(**self.command("prompt", json.dumps({"text": text}), name=name))

    def answers(self, ask: dict[str, Any], allow: bool) -> None:
        shown = hashlib.sha256(self.texts[ask["id"]].encode()).digest()
        body = {"ask": ask["id"], "of": b64(shown), "allow": allow}
        self.page(**self.command("answer", json.dumps(body)))


def ended(window: Window, short: str) -> None:
    """The person leaves the program: its exit code is the command's."""
    window.types("\x03")
    window.shows("Goodbye.")
    assert window.process.wait(15) == 7
    assert os.listdir(short) == []


@pytest.mark.parametrize(("kind", "tool"), [("vibe", "bash"), ("agy", "run_command")])
def test_a_page_directs_the_program_in_the_window(
    binary: Binary,
    host: RemoteHost,
    short: str,
    kind: str,
    tool: str,
) -> None:
    with started(binary, short, kind, "--add-dir", "mine") as window:
        page = Page(host)
        hello = page.opened()
        assert hello["agent"] == kind
        about = json.loads(hello["about"])
        # It takes a prompt back, and none into the work that runs.
        assert (about["back"], about["now"]) == (True, False)
        window.shows("> ")
        program = json.loads((binary.directory / "program.json").read_text("utf-8"))
        assert program["window"] == [100, 40]
        # The person's own folder stays, beside neosian's.
        assert program["args"][-2:] == ["--add-dir", "mine"]

        page.prompts("one", "Say hello\nand more")
        assert page.of_kind("start", begun="one")
        assert page.of_kind("text")["add"] == "You said: Say hello\nand more"
        end = page.of_kind("end")
        assert (end["stopped"], end["failed"]) == (False, None)

        for allow, last in [(True, "Done."), (False, "Then not.")]:
            page.prompts(last, f"run {COMMAND}")
            ask = page.of_kind("ask")
            assert (ask["tool"], ask["detail"], ask["long"]) == (tool, COMMAND, False)
            page.answers(ask, allow)
            given = page.of_kind("answered")
            assert (given["by"], given["allow"]) == ("remote", allow)
            assert page.of_kind("done")["ok"] is allow
            assert page.of_kind("text")["add"] == last
            page.of_kind("end")

        # What the person types there is theirs, and the page hears it.
        window.types("from here\r")
        said = page.of_kind("said")
        assert (said["text"], said["from"]) == ("from here", "terminal")
        page.of_kind("end")
        page.prompts("three", "/clear")
        assert page.of_kind("refused")["why"] == "terminal"
        ended(window, short)


def test_a_new_conversation_in_the_window_is_a_new_one_on_the_page(
    binary: Binary, host: RemoteHost, short: str
) -> None:
    with started(binary, short, "vibe") as window:
        page = Page(host)
        page.opened()
        page.prompts("one", "Say hello")
        page.of_kind("end")
        window.types("/clear\r")
        other = Page(host)
        other.opened()
        assert other.run != page.run
        other.prompts("two", "Say more")
        assert other.of_kind("text")["add"] == "You said: Say more"
        ended(window, short)


def test_a_draft_in_the_window_holds_what_the_page_sends(
    binary: Binary, host: RemoteHost, short: str
) -> None:
    with started(binary, short, "vibe") as window:
        page = Page(host)
        page.opened()
        window.shows("> ")
        window.types("half a")
        window.shows("half a")
        time.sleep(0.5)
        page.prompts("one", "Say hello")

        def held() -> bool:
            while (found := page.told())["type"] != "state":
                pass
            return json.loads(found["about"]).get("held") is True

        while not held():
            pass
        # Once it is gone, the prompt goes in by itself.
        window.types("\x15")
        assert page.of_kind("start", begun="one")
        page.of_kind("end")
        page.prompts("two", "Say more")
        page.of_kind("end")
        ended(window, short)


def test_the_window_can_be_another_size_and_can_be_closed(
    binary: Binary, host: RemoteHost, short: str
) -> None:
    with started(binary, short, "agy") as window:
        page = Page(host)
        page.opened()
        window.shows("? for shortcuts")
        smaller = struct.pack("HHHH", 30, 70, 0, 0)
        fcntl.ioctl(window.line, termios.TIOCSWINSZ, smaller)
        page.prompts("one", "Say hello")
        page.of_kind("end")
        program = json.loads((binary.directory / "program.json").read_text("utf-8"))
        window.process.terminate()
        assert window.process.wait(15) != 0
        with pytest.raises(ProcessLookupError):
            os.kill(program["pid"], 0)
        assert os.listdir(short) == []


@pytest.mark.usefixtures("host")
def test_it_needs_a_window(binary: Binary) -> None:
    commands = binary.directory / "commands"
    commands.mkdir()
    typed_double.install(commands, "vibe")
    env = {**binary.environment(), **TRUST, "PATH": str(commands)}
    found = subprocess.run(
        [str(binary.executable), "remote", "vibe"],
        cwd=binary.directory,
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=15,
    )
    assert found.returncode != 0
    assert "window" in found.stderr
    assert not (binary.directory / "program.json").exists()


def test_the_hook_never_stands_in_the_way(binary: Binary, short: str) -> None:
    """The program goes on, whatever neosian does."""
    for kind, answer in [("vibe", ""), ("agy", "{}")]:
        for given in ["{}", "no JSON", ""]:
            found = subprocess.run(
                [str(binary.executable), "remote", "hook", kind, f"{short}/none"],
                env=binary.environment(),
                input=given,
                capture_output=True,
                text=True,
                timeout=10,
            )
            assert (found.returncode, found.stdout.strip()) == (0, answer)
            assert found.stderr == ""
