"""`neosian remote attach`: what passes between an open session and a page."""

from __future__ import annotations

import hashlib
import json
import re
import time
import uuid
from collections.abc import Iterator
from typing import Any

import pytest

from tests.contract.chat_support import login_unasked
from tests.contract.profile_support import run
from tests.contract.remote_support import (
    RemoteHost,
    Session,
    attached,
    remote_host,
    switch,
)
from tests.contract.support import Binary
from tests.contract.test_machine_login import SECRET, TRUST

pytestmark = pytest.mark.contract
SAID = {"kind": "said", "id": None, "text": "Go", "from": "terminal", "later": False}
START = {"kind": "start", "begun": None}


@pytest.fixture
def host(binary: Binary) -> Iterator[RemoteHost]:
    with remote_host() as found:
        found.person = "allowed"
        login_unasked(binary, found)
        result = run(binary, "remote", "on", env=TRUST)
        assert result.returncode == 0, (result.stdout, result.stderr)
        yield found


def ready(session: Session) -> dict[str, Any]:
    hello = session.told()
    session.page(type="ready")
    assert session.line()["event"] == "ready"
    return hello


def prompt(text: Any, name: str | None = None) -> dict[str, Any]:
    body = json.dumps({"text": text})
    return {"type": "prompt", "id": name or str(uuid.uuid4()), "body": body}


def answer(ask: str, allow: Any, **more: Any) -> dict[str, Any]:
    body = json.dumps({"ask": ask, "allow": allow, **more})
    return {"type": "answer", "body": body}


def test_the_host_learns_that_a_session_is_open_and_nothing_it_holds(
    binary: Binary, host: RemoteHost
) -> None:
    folder = str(binary.directory / "shop")
    with attached(binary, host, "--folder", folder) as session:
        session.does(SAID, START, {"kind": "model", "model": "opus"})
        hello = ready(session)
        name = hashlib.sha256(b"claude-code\0native-1").hexdigest()[:32]
        assert re.fullmatch("[0-9a-f]{32}", hello.pop("run"))
        assert re.fullmatch(r"[\d-]{10}T[\d:.]+Z", hello.pop("asked_at"))
        assert json.loads(hello.pop("about"))["folder"] == "shop"
        assert hello.pop("state") in ("ready", "working")
        assert hello == {"type": "hello", "session": name, "agent": "claude-code"}
        assert host.calls[-1][:2] == ("/remote/attach", f"Bearer {SECRET}")
        session.does({"kind": "ask", "id": "1", "tool": "Bash", "detail": "rm x"})
        states = [session.told()]
        while states[-1]["state"] != "waiting":
            states.append(session.told())
        # The text of the session stays here until a page asks.
        assert {one["type"] for one in states} == {"state"}
        assert set(states[-1]) == {"type", "state", "asked_at", "about"}
        assert json.loads(states[-1]["about"]) == {"folder": "shop", "model": "opus"}


def test_a_page_reads_on_from_what_it_has(binary: Binary, host: RemoteHost) -> None:
    with attached(binary, host) as session:
        run_ = ready(session)["run"]
        empty = session.read(None, 0)
        assert (empty["run"], empty["first"], empty["after"]) == (run_, 1, 0)
        assert (empty["watch"], empty["events"]) == ("w", [])
        watched = session.line()
        assert (watched["event"], watched["by"]) == ("watched", 1)
        assert "a page follows" in watched["status"]
        # Asked before there is something: the answer comes when there is.
        session.page(type="read", watch="w", run=run_, after=0)
        time.sleep(0.2)
        began = time.monotonic()
        session.does(SAID)
        first = session.events()
        assert time.monotonic() - began < 0.4
        assert [json.loads(one)["text"] for one in first["events"]] == ["Go"]
        session.does(START, {"kind": "text", "step": "1", "add": "x" * 9_000})
        more = session.read(run_, 1)
        assert (more["after"], len(more["events"])) == (1, 2)
        assert len(json.loads(more["events"][1])["add"]) == 6_002
        # Another page, and one that knew an earlier start.
        assert len(session.read("0" * 32, 2, "other")["events"]) == 3
        assert session.line()["by"] == 2
        assert session.end() == 0


def test_the_page_is_told_that_the_session_closed(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        run_ = ready(session)["run"]
        session.page(type="read", watch="w", run=run_, after=0)
        time.sleep(0.3)
        assert session.end() == 0
        assert json.loads(session.events()["events"][0])["kind"] == "closed"
        assert session.told() == {"type": "closed"}


def test_a_prompt_goes_to_the_plugin_once_and_whole(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        session.told()
        # Before the host is ready nothing of it counts.
        session.page(**prompt("too early"))
        session.page(type="ready")
        assert session.line()["event"] == "ready"
        text = '!ls\n/clear "ü" \u202e'
        one = prompt(text, "a")
        for frame in (one, one, prompt("again", "a")):
            session.page(**frame)
        for bad in (
            prompt(""),
            prompt(" \n"),
            prompt("x" * 20_001),
            prompt(5),
            {"type": "prompt", "id": "b", "body": "no JSON"},
            {"type": "prompt", "body": "{}"},
            {"type": "run", "command": "rm -rf /"},
            answer("nothing asked", True),
        ):
            session.page(**bad)
        session.page(type="stop")
        assert session.line() == {"do": "prompt", "id": "a", "text": text}
        assert session.line() == {"do": "stop"}
        # One that is too long is not lost without a word.
        given = [json.loads(one) for one in session.read(None, 0)["events"]]
        assert [(one["kind"], one["why"]) for one in given] == [("refused", "long")]


def test_an_answer_counts_once_for_a_question_that_is_open(
    binary: Binary, host: RemoteHost
) -> None:
    def ask(name: str) -> dict[str, Any]:
        return {"kind": "ask", "id": name, "tool": "Bash", "detail": "rm x"}

    with attached(binary, host) as session:
        run_ = ready(session)["run"]
        session.does(START, ask("1"), ask("2"), {"kind": "answered", "id": "2"})
        assert len(session.read(None, 0)["events"]) == 4
        assert session.line()["event"] == "watched"
        for frame in (
            answer("2", True),
            answer("1", "true"),
            answer("1", False),
            answer("1", True),
        ):
            session.page(**frame)
        no = session.line()
        assert (no["do"], no["id"], no["allow"]) == ("answer", "1", False)
        assert "refused" in no["message"]
        session.does(ask("4") | {"questions": [{"question": "Colour?"}]})
        session.read(run_, 4)
        session.page(**answer("4", False))
        assert "no answer" in session.line()["message"]
        session.does({"kind": "answered", "id": "1"}, ask("3"))
        session.read(run_, 6)
        session.page(**answer("3", True, answers={"Colour?": "Red"}))
        yes = session.line()
        assert (yes["id"], yes["allow"]) == ("3", True)
        assert yes["answers"] == {"Colour?": "Red"}


def test_turned_off_here_ends_it_without_a_network(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        ready(session)
        switch(binary).unlink()
        began = time.monotonic()
        stopped = session.line()
        assert time.monotonic() - began < 3
        assert (stopped["event"], session.process.wait(5)) == ("stopped", 1)
        # Nothing comes through any more, whatever the host sends.
        session.page(**prompt("still there?"))
        assert session.process.stdout is not None
        assert session.process.stdout.read() == ""
    with attached(binary, host) as again:
        assert "off on this computer" in again.line()["reason"]
        assert again.process.wait(5) == 1


@pytest.mark.parametrize("code", [4401, 4403])
def test_turned_off_there_ends_it_too(
    binary: Binary, host: RemoteHost, code: int
) -> None:
    with attached(binary, host) as session:
        ready(session)
        host.tell.put((code, "off"))
        assert "not allowed" in session.line()["reason"]
        assert session.process.wait(5) == 1


def test_a_lost_connection_is_opened_again_with_all_that_happened(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        run_ = ready(session)["run"]
        session.does(SAID)
        assert len(session.read(run_, 0)["events"]) == 1
        assert session.line()["by"] == 1
        host.tell.put((1012, "restarting"))
        while (hello := session.told())["type"] != "hello":
            pass
        assert hello["run"] == run_
        session.page(type="ready")
        assert [session.line()["event"] for _ in range(2)] == ["watched", "ready"]
        session.does(START)
        assert len(session.read(run_, 1)["events"]) == 1


def test_a_refused_handshake_is_final_and_a_busy_host_is_not(
    binary: Binary, host: RemoteHost
) -> None:
    host.handshake = 403
    with attached(binary, host) as session:
        assert "not allowed" in session.line()["reason"]
        assert session.process.wait(5) == 1
    host.handshake = 503
    with attached(binary, host) as session:
        time.sleep(0.5)
        assert session.process.poll() is None
        host.handshake = 101
        assert ready(session)["type"] == "hello"
