"""`neosian remote attach`: what passes between an open session and a page."""

from __future__ import annotations

import base64
import hashlib
import json
import os
import random
import re
import struct
import time
import zlib
from collections.abc import Iterator
from typing import Any

import pytest
from cryptography.exceptions import InvalidTag

from tests.contract.chat_crypto import b64
from tests.contract.profile_support import run
from tests.contract.remote_support import (
    Keys,
    RemoteHost,
    attached,
    remote_host,
    signed_in,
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
        assert signed_in(binary, found)["remote"]["on"] is True
        yield found


def drawn(width: int, height: int) -> bytes:
    """A picture file with noise in it, so that it is large, and with a note."""
    noise = random.Random(1)
    rows = b"".join(b"\0" + noise.randbytes(width * 3) for _ in range(height))
    about = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    parts = {
        b"IHDR": about,
        b"tEXt": b"Comment\0private note",
        b"IDAT": zlib.compress(rows),
        b"IEND": b"",
    }
    chunks = (
        struct.pack(">I", len(data))
        + kind
        + data
        + struct.pack(">I", zlib.crc32(kind + data))
        for kind, data in parts.items()
    )
    return b"\x89PNG\r\n\x1a\n" + b"".join(chunks)


def body(text: Any) -> str:
    return json.dumps({"text": text})


def answer(shown: str, allow: Any, **more: Any) -> str:
    """The answer of a page to the question it shows."""
    of = b64(hashlib.sha256(shown.encode()).digest())
    ask = json.loads(shown)["id"]
    return json.dumps({"ask": ask, "of": of, "allow": allow, **more})


def turn(binary: Binary, on: bool) -> None:
    result = run(binary, "remote", "on" if on else "off", env=TRUST)
    assert result.returncode == 0, (result.stdout, result.stderr)


def test_the_host_learns_that_a_session_is_open_and_nothing_it_holds(
    binary: Binary, host: RemoteHost
) -> None:
    folder = str(binary.directory / "shop")
    with attached(binary, host, "--folder", folder) as session:
        session.does(SAID, START, {"kind": "model", "model": "opus"})
        hello = session.ready()
        name = hashlib.sha256(b"claude-code\0native-1").hexdigest()[:32]
        assert re.fullmatch("[0-9a-f]{32}", hello.pop("run"))
        assert re.fullmatch(r"[\d-]{10}T[\d:.]+Z", hello.pop("asked_at"))
        assert json.loads(hello.pop("about"))["folder"] == "shop"
        assert hello.pop("state") in ("ready", "working")
        assert hello == {"type": "hello", "agent": "claude-code"}
        here = dict(session.here)
        assert re.fullmatch(r"[\w-]{43}", here.pop("number"))
        signer = {"signer": host.here and host.here["signer"], "passkey": "cA"}
        assert here == {"type": "here", "session": name, "on": True, **signer}
        assert host.calls[-1][:2] == ("/remote/attach", f"Bearer {SECRET}")
        session.does({"kind": "ask", "id": "1", "tool": "Bash", "detail": "rm x"})
        states = [session.told()]
        while states[-1]["state"] != "waiting":
            states.append(session.told())
        # The text of the session stays here until a page asks.
        assert {one["type"] for one in states} == {"state"}
        assert set(states[-1]) == {"type", "state", "asked_at", "about"}
        about = json.loads(states[-1]["about"])
        # The name under which the person's chats have the session.
        assert about.pop("session").startswith("w-")
        known = {"folder": "shop", "model": "opus"}
        assert about == {**known, "files": True, "back": True, "now": True}


def test_the_list_hears_what_the_agent_does_while_a_page_shows_it(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        session.ready()
        step = {"kind": "tool", "id": "1", "tool": "Bash", "detail": "npm test"}
        session.does(START, step)
        assert "doing" not in session.stood("working")
        # Only for a browser that the person let in, for this computer, and for a moment.
        session.page(**session.look(keys=Keys(host.keys.account)))
        session.page(**session.look(of="another"))
        session.page(**session.look(at=int(time.time()) - 90))
        session.does({"kind": "end"})
        assert "doing" not in session.stood("ready")
        session.does(START, step)
        assert "doing" not in session.stood("working")
        session.page(**session.look())
        said = json.loads(session.stood("working")["doing"])
        assert said == {"tool": "Bash", "detail": "npm test"}
        session.does({"kind": "end"})
        assert "doing" not in session.stood("ready")


def test_a_page_reads_on_from_what_it_has(binary: Binary, host: RemoteHost) -> None:
    with attached(binary, host) as session:
        run_ = session.ready()["run"]
        empty = session.read(None, 0)
        assert (empty["run"], empty["first"], empty["after"]) == (run_, 1, 0)
        assert (empty["watch"], empty["events"]) == ("w", [])
        watched = session.line()
        assert (watched["event"], watched["by"]) == ("watched", 1)
        assert "a page follows" in watched["status"]
        # Asked before there is something: the answer comes when there is.
        session.page(**session.visit(run_, 0))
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


def test_a_page_sees_what_the_agent_looked_at(binary: Binary, host: RemoteHost) -> None:
    file = drawn(1200, 800)
    looked = {"kind": "picture", "of": "1", "data": base64.b64encode(file).decode()}
    step = {"kind": "tool", "id": "1", "tool": "Read", "detail": "shot.png"}
    done = {"kind": "done", "id": "1", "ok": True, "output": ""}
    with attached(binary, host) as session:
        run_ = session.ready()["run"]
        session.does(START, step, looked, done)
        # The page is told of it. The picture itself waits here until it asks.
        found = session.read(None, 0)
        while len(found["events"]) < 3:
            found = session.read(None, 0)
        event = json.loads(found["events"][-1])
        [named] = event["pictures"]
        assert (named["width"], named["height"]) == (1200, 800)
        assert set(named) == {"id", "width", "height"}
        assert "data" not in event and len(found["events"]) == 3

        small = session.sees(named["id"])
        assert small[:3] == b"\xff\xd8\xff" or small[:4] == b"\x89PNG"
        large = session.sees(named["id"], "large")
        assert len(small) <= 48 * 1024 < len(large) <= 1520 * 1024
        assert session.passed[-1]["parts"] > 1
        # The file itself never goes out, with all that a camera or a tool wrote in it.
        assert b"private note" in file
        assert b"private note" not in large + small

        assert session.sees("0" * 32) == b""
        assert session.sees(named["id"], run="0" * 32) == b""
        # Whom the person did not let in gets no answer, nor one with another's words.
        stranger = Keys(host.account)
        for other in ({"keys": stranger}, {"of": "another"}, {"at": 1}):
            visit = session.visit(None, 0, **other)
            signs = {key: visit[key] for key in ("watch", "at", "sign", "by")}
            see = {"type": "see", "run": run_, "picture": named["id"], "size": "small"}
            session.page(**see, **signs)
        time.sleep(0.3)
        assert session.host.said.empty()

        # Turned off, it is forgotten here.
        assert session.line()["event"] == "watched"
        turn(binary, False)
        assert session.line()["event"] == "off"
        assert session.stands()["on"] is False
        turn(binary, True)
        session.ready()
        assert session.sees(named["id"]) == b""


def test_the_page_is_told_that_the_session_closed(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        run_ = session.ready()["run"]
        session.page(**session.visit(run_, 0))
        time.sleep(0.3)
        assert session.end() == 0
        assert json.loads(session.events()["events"][0])["kind"] == "closed"
        assert session.told() == {"type": "closed"}


def test_a_prompt_goes_to_the_plugin_once_and_whole(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        assert session.stands()["on"] is True
        session.run = session.told()["run"]
        # Before the host is ready nothing of it counts.
        session.page(**session.command("prompt", body("too early")))
        session.page(type="ready")
        assert session.line()["event"] == "ready"
        text = '!ls\n/clear "ü" \u202e'
        one = session.command("prompt", body(text), name="a")
        for frame in (one, one, session.command("prompt", body("again"), name="a")):
            session.page(**frame)
        for bad in (
            session.command("prompt", body("")),
            session.command("prompt", body(" \n")),
            session.command("prompt", body("x" * 20_001)),
            session.command("prompt", body(5)),
            session.command("prompt", "no JSON"),
            {"type": "prompt", "body": body("unsigned"), "id": "c"},
            {"type": "stop"},
            {"type": "run", "command": "rm -rf /"},
            session.command("answer", answer('{"id": "nothing asked"}', True)),
        ):
            session.page(**bad)
        session.page(**session.command("stop"))
        assert session.line() == {"do": "prompt", "id": "a", "text": text}
        assert session.line() == {"do": "stop"}
        # One that is too long is not lost without a word.
        given = [json.loads(one) for one in session.read(None, 0)["events"]]
        assert [(one["kind"], one["why"]) for one in given] == [("refused", "long")]


def test_only_what_the_person_signed_for_this_session_reaches_it(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        run_ = session.ready()["run"]
        eve = Keys(host.account)
        now = int(time.time())
        ours = {"text": "ours"}

        def prompt(**other: Any) -> dict[str, Any]:
            return session.command("prompt", json.dumps(ours), **other)

        changed = {**prompt(), "body": prompt()["body"]}
        for forged in (
            changed,
            {**prompt(), "id": "another"},
            {**prompt(), "at": now + 1},
            {**prompt(), "type": "answer"},
            prompt(session="b" * 32),
            prompt(run="0" * 32),
            prompt(keys=eve),
            prompt(keys=eve, by=host.keys.by()),
            prompt(by=host.keys.by(now - 91 * 86_400)),
            prompt(by=host.keys.by(now + 900)),
            {**prompt(), "by": {**host.keys.by(), "since": now - 5}},
        ):
            session.page(**forged)
        # Theirs, but not from now: the page hears why.
        session.page(**prompt(at=now - 400, name="old"))
        session.page(**prompt(at=now + 400, name="new"))
        session.page(**prompt(name="ours"))
        assert session.line() == {"do": "prompt", "id": "ours", **ours}
        # Nor does anybody else read along.
        for forged in (
            session.visit(run_, 0, "x", keys=eve),
            session.visit(run_, 0, "x", of="w"),
            session.visit(run_, 0, "x", by=host.keys.by(now - 91 * 86_400)),
            {**session.visit(run_, 0), "watch": "x"},
        ):
            session.page(**forged)
        given = session.read(run_, 0)
        assert given["watch"] == "w"
        why = [(one["id"], one["why"]) for one in map(json.loads, given["events"])]
        assert why == [("old", "clock"), ("new", "clock")]
        assert session.line()["event"] == "watched"
        session.page(**session.visit(run_, 0, "x", at=now - 1000))
        assert "the clock" in session.line()["status"]


def test_the_host_cannot_read_what_it_passes_on(
    binary: Binary, host: RemoteHost
) -> None:
    folder = str(binary.directory / "secret-shop")
    with attached(binary, host, "--folder", folder) as session:
        run_ = session.ready()["run"]
        session.does({"kind": "model", "model": "secret-model"}, START)
        assert "secret-model" in session.stood("working")["about"]
        session.page(**session.look())
        step = {"kind": "tool", "id": "1", "tool": "Bash", "detail": "cat secret"}
        session.does({**SAID, "text": "a secret plan"}, step)
        while "cat secret" not in (shown := session.stood("working")).get("doing", ""):
            pass
        assert set(shown) == {"type", "state", "asked_at", "about", "doing"}
        assert "a secret plan" in "".join(session.read(run_, 0)["events"])
        given = session.command("prompt", body("another secret"))
        session.page(**given)
        session.does({"kind": "end"})
        while session.line().get("text") != "another secret":
            pass
        # All of it went over the host, and none of it in words that it can read.
        assert "secret" not in json.dumps([*session.passed, given])


def test_newer_keys_of_the_person_are_taken_and_plain_words_are_not(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        run_ = session.ready()["run"]
        session.page(**session.command("prompt", body("plain"), plain=True, name="a"))
        for what in ("answer", "now"):
            session.page(**session.command(what, "{}", plain=True, name=what))
        given = session.read(run_, 0)["events"]
        while len(given) < 3:
            given = session.read(run_, 0)["events"]
        why = [(one["id"], one["why"]) for one in map(json.loads, given)]
        assert why == [("a", "keys"), ("answer", "keys"), ("now", "keys")]
        # They removed another computer: their browser made new keys and sealed them to
        # this one. What it sends next uses them.
        links = host.proofs
        host.ada.seeds.append(os.urandom(32))
        for public, proof in links.items():
            host.sealed[public] = host.ada.keyring(public, proof)
        assert session.line()["event"] == "watched"
        time.sleep(10)
        session.page(**session.command("prompt", body("sealed anew"), name="b"))
        assert session.line() == {"do": "prompt", "id": "b", "text": "sealed anew"}
        session.does({**SAID, "text": "after"})
        found = session.read(run_, 3)["events"]
        assert "after" in "".join(found)
        with pytest.raises(InvalidTag):
            last = session.passed[-1]
            session.opens(run_, last["events"][-1], "event", 4, generation=1)


def test_an_answer_counts_once_for_a_question_that_is_open(
    binary: Binary, host: RemoteHost
) -> None:
    def ask(name: str) -> dict[str, Any]:
        return {"kind": "ask", "id": name, "tool": "Bash", "detail": "rm x"}

    with attached(binary, host) as session:
        run_ = session.ready()["run"]
        session.does(START, ask("1"), ask("2"), {"kind": "answered", "id": "2"})
        _, first, second, _ = session.read(None, 0)["events"]
        assert session.line()["event"] == "watched"
        other = first.replace("rm x", "ls")
        assert other != first
        for body in (
            answer(second, True),
            answer(first, "true"),
            # The page showed something else than the agent asked.
            answer(other, True),
            answer(other, False),
            json.dumps({"ask": "1", "allow": True}),
            answer(first, False),
            answer(first, True),
        ):
            session.page(**session.command("answer", body))
        no = session.line()
        assert (no["do"], no["id"], no["allow"]) == ("answer", "1", False)
        assert "refused" in no["message"]
        session.does(ask("4") | {"questions": [{"question": "Colour?"}]})
        (fourth,) = session.read(run_, 4)["events"]
        session.page(**session.command("answer", answer(fourth, False)))
        assert "no answer" in session.line()["message"]
        session.does({"kind": "answered", "id": "1"}, ask("3"))
        third = session.read(run_, 6)["events"][0]
        yes = answer(third, True, answers={"Colour?": "Red"})
        session.page(**session.command("answer", yes))
        given = session.line()
        assert (given["id"], given["allow"]) == ("3", True)
        assert given["answers"] == {"Colour?": "Red"}


def test_turned_off_here_nothing_comes_through_until_it_is_on_again(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        run_ = session.ready()["run"]
        number = session.here["number"]
        session.does(SAID)
        before = session.command("prompt", body("before"))
        turn(binary, on=False)
        began = time.monotonic()
        # Whatever the host still sends, and also in the moment before it is seen.
        session.page(**before)
        assert session.line() == {"event": "off", "status": None}
        assert time.monotonic() - began < 3
        assert session.stands()["on"] is False
        assert session.here["number"] != number
        session.page(type="ready")
        session.page(**session.command("prompt", body("still there?")))
        session.page(**session.visit(run_, 0))
        # The session goes on, and so does what is known of it here.
        session.does(START, {"kind": "end"})
        turn(binary, on=True)
        assert session.ready()["run"] != run_
        # What was signed before counts for nothing now.
        session.page(**before)
        session.page(**session.command("prompt", body("after"), run=run_))
        session.page(**session.command("prompt", body("again"), name="b"))
        assert session.line() == {"do": "prompt", "id": "b", "text": "again"}
        kinds = [json.loads(one)["kind"] for one in session.read(run_, 9)["events"]]
        assert kinds == ["said", "start", "end"]


def test_the_person_turns_it_on_and_off_in_the_web_app(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        session.ready()
        session.page(type="off")
        assert session.line()["event"] == "off"
        assert session.stands()["on"] is False
        off = session.here["number"]
        assert "\non = false" in switch(binary).read_text()
        now = int(time.time())
        for forged in (
            Keys(host.account).yes(off),
            host.keys.yes("A" * 43),
            host.keys.yes(off, now - 31 * 86_400),
            {**host.keys.yes(off), "at": now - 60},
            {"type": "on"},
        ):
            session.page(**forged)
        time.sleep(0.5)
        assert "\non = false" in switch(binary).read_text()
        yes = host.keys.yes(off)
        session.page(**yes)
        session.ready()
        assert session.here["number"] != off
        # The same yes does not count a second time.
        turn(binary, on=False)
        assert session.stands()["on"] is False
        session.page(**yes)
        time.sleep(0.5)
        assert "\non = false" in switch(binary).read_text()


def test_without_the_persons_key_it_is_over(binary: Binary, host: RemoteHost) -> None:
    with attached(binary, host) as session:
        session.ready()
        switch(binary).unlink()
        assert "cannot be directed yet" in session.line()["reason"]
        assert session.process.wait(5) == 1
    with attached(binary, host) as again:
        assert again.line()["event"] == "stopped"
        assert again.process.wait(5) == 1


@pytest.mark.parametrize("code", [4401, 4403])
def test_a_computer_that_was_removed_stops(
    binary: Binary, host: RemoteHost, code: int
) -> None:
    with attached(binary, host) as session:
        session.ready()
        host.tell.put((code, "off"))
        assert "refused this computer" in session.line()["reason"]
        assert session.process.wait(5) == 1


def test_a_lost_connection_is_opened_again_with_all_that_happened(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        run_ = session.ready()["run"]
        session.does(SAID)
        assert len(session.read(run_, 0)["events"]) == 1
        assert session.line()["by"] == 1
        host.tell.put((1012, "restarting"))
        assert session.opened()["run"] == run_
        assert [session.line()["event"] for _ in range(2)] == ["watched", "ready"]
        session.does(START)
        assert len(session.read(run_, 1)["events"]) == 1


def test_a_refused_handshake_is_final_and_a_busy_host_is_not(
    binary: Binary, host: RemoteHost
) -> None:
    host.handshake = 403
    with attached(binary, host) as session:
        assert "refused this computer" in session.line()["reason"]
        assert session.process.wait(5) == 1
    host.handshake = 503
    with attached(binary, host) as session:
        time.sleep(0.5)
        assert session.process.poll() is None
        host.handshake = 101
        assert session.ready()["type"] == "hello"
