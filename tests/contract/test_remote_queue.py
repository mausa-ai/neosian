"""Prompts that the person sends while the agent works: they wait here, and the
person can still send one into the work that runs, or take it back."""

from __future__ import annotations

import json
from collections.abc import Iterator
from typing import Any

import pytest

from tests.contract.harness_support import eventually
from tests.contract.remote_support import (
    RemoteHost,
    Session,
    attached,
    remote_host,
    signed_in,
)
from tests.contract.support import Binary
from tests.contract.test_remote import turn
from tests.contract.test_remote_files import LINE, given, orders, sends

pytestmark = pytest.mark.contract
START = {"kind": "start", "begun": None}
END = {"kind": "end", "stopped": False}


@pytest.fixture
def host(binary: Binary) -> Iterator[RemoteHost]:
    with remote_host() as found:
        assert signed_in(binary, found)["remote"]["on"] is True
        yield found


class Page:
    """A page that reads along, event after event."""

    def __init__(self, session: Session) -> None:
        self.session = session
        self.after = 0
        self.rest: list[dict[str, Any]] = []

    def next(self) -> dict[str, Any]:
        while not self.rest:
            found = self.session.read(self.session.run, self.after)
            self.rest = [json.loads(one) for one in found["events"]]
            self.after += len(self.rest)
        event = self.rest.pop(0)
        return {key: value for key, value in event.items() if key != "at"}


def means(session: Session, what: str, prompt: str) -> None:
    """The person says what becomes of a prompt that waits."""
    session.page(**session.command(what, json.dumps({"prompt": prompt})))


def waits(prompt: str, text: str) -> dict[str, Any]:
    said = {"kind": "said", "id": prompt, "text": text, "from": "remote"}
    return {**said, "later": True, "files": []}


def test_the_agent_gets_one_prompt_after_each_turn(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        # The page offers it only where neosian can.
        assert json.loads(session.ready()["about"])["now"] is True
        page = Page(session)
        session.does(START)
        assert page.next() == START
        first, second = sends(session, "First"), sends(session, "Second")
        assert [page.next(), page.next()] == [
            waits(first, "First"),
            waits(second, "Second"),
        ]
        # Nothing reaches the agent before its turn is over, and then only one.
        session.does(END)
        assert orders(session) == {"do": "prompt", "id": first, "text": "First"}
        assert page.next() == END
        said = {**waits(first, "First"), "later": False}
        del said["files"]
        session.does(said, {"kind": "start", "begun": first})
        assert [page.next(), page.next()] == [said, {"kind": "start", "begun": first}]
        # After a stop the next one goes on as well.
        session.page(**session.command("stop"))
        assert orders(session) == {"do": "stop"}
        session.does({"kind": "end", "stopped": True})
        assert orders(session) == {"do": "prompt", "id": second, "text": "Second"}


def test_one_that_the_agent_refuses_holds_up_nothing(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        session.ready()
        first, second = sends(session, "/nothing"), sends(session, "Second")
        assert orders(session)["id"] == first
        page = Page(session)
        assert page.next() == waits(second, "Second")
        session.does({"kind": "refused", "id": first, "why": "unknown"})
        assert orders(session)["id"] == second


def test_the_person_sends_one_into_the_work_or_takes_it_back(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        session.ready()
        session.does(START)
        page = Page(session)
        assert page.next() == START
        texts = ("First", "Second", "/compact", "Fourth")
        ids = [sends(session, text) for text in texts]
        for name, text in zip(ids, texts, strict=True):
            assert page.next() == waits(name, text)
        first, second, command, fourth = ids
        means(session, "now", second)
        told = {"do": "prompt", "id": second, "text": "Second", "now": True}
        assert orders(session) == told
        assert page.next() == {"kind": "now", "id": second}
        means(session, "back", first)
        assert page.next() == {"kind": "refused", "id": first, "why": "taken"}
        # A command runs by itself; what is unknown, gone or given already is nobody's.
        for what, name in (
            ("now", command),
            ("now", second),
            ("back", second),
            ("back", first),
            ("now", "nothing"),
        ):
            means(session, what, name)
        session.page(**session.command("back", "no JSON"))
        forged = session.command("now", json.dumps({"prompt": fourth}))
        session.page(**{**forged, "type": "back"})
        session.does(END)
        assert orders(session)["id"] == command
        assert page.next() == END
        session.does({"kind": "start", "begun": command}, END)
        assert orders(session)["id"] == fourth


def test_a_question_to_the_person_holds_up_what_waits(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        session.ready()
        session.does(START, {"kind": "ask", "id": "a", "tool": "Bash", "detail": "ls"})
        page = Page(session)
        assert [page.next()["kind"], page.next()["kind"]] == ["start", "ask"]
        name = sends(session, "Later")
        assert page.next() == waits(name, "Later")
        session.does(END)
        assert orders(session)["id"] == name


def test_files_wait_with_their_prompt_and_go_when_it_is_taken_back(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        session.ready()
        session.does(START)
        page = Page(session)
        assert page.next() == START
        first = sends(session, "", host.takes("a.txt", b"one"))
        second = sends(session, "Look", host.takes("b.txt", b"second"))
        said = page.next(), page.next()
        assert [one["files"] for one in said] == [
            [{"name": "a.txt", "bytes": 3}],
            [{"name": "b.txt", "bytes": 6}],
        ]
        assert eventually(lambda: len(given(binary)) == 2)
        means(session, "back", first)
        assert page.next()["why"] == "taken"
        assert eventually(lambda: [one.name for one in given(binary)] == ["b.txt"])
        means(session, "now", second)
        told = orders(session)
        assert (told["id"], told["now"]) == (second, True)
        assert LINE in told["text"] and len(told["files"]) == 1


def test_what_waits_is_let_go_when_it_is_turned_off_here(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        session.ready()
        session.does(START)
        page = Page(session)
        assert page.next() == START
        name = sends(session, "Later", host.takes("a.txt", b"one"))
        assert page.next()["later"] is True
        assert eventually(lambda: len(given(binary)) == 1)
        turn(binary, on=False)
        while session.stands()["on"] is True:
            pass
        assert given(binary) == []
        session.does(END)
        turn(binary, on=True)
        session.opened()
        found = [json.loads(one) for one in session.read(None, 0)["events"]]
        over = {"kind": "refused", "id": name, "why": "over"}
        assert over in [{key: one[key] for key in over if key in one} for one in found]
        # Nothing of it is handed on afterwards.
        last = sends(session, "New")
        assert orders(session)["id"] == last


def test_so_many_can_wait_and_no_more(binary: Binary, host: RemoteHost) -> None:
    with attached(binary, host) as session:
        session.ready()
        page = Page(session)
        session.does(START)
        assert page.next() == START
        for place in range(20):
            sends(session, f"Number {place}")
            assert page.next()["text"] == f"Number {place}"
        late = sends(session, "One too many")
        assert page.next() == {"kind": "refused", "id": late, "why": "many"}
        # There is room again once the agent has one.
        session.does(END)
        assert orders(session)["text"] == "Number 0"
        assert page.next() == END
        sends(session, "Now it fits")
        assert page.next()["text"] == "Now it fits"


def test_what_waits_is_still_there_after_long_work(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        session.ready()
        session.does(START)
        page = Page(session)
        assert page.next() == START
        sent = [sends(session, text) for text in ("First", "Second", "Third")]
        assert [page.next()["id"] for _ in sent] == sent
        # More than the computer keeps of a session.
        long = {"kind": "said", "id": None, "from": "other", "text": "x" * 20_000}
        session.does(*[{**long, "later": False}] * 230)
        assert eventually(lambda: session.read(session.run, 0)["first"] > 4)
        # A page that comes now still has all of them, in their order.
        found: list[str] = []
        after = 0
        while len(found) < 3:
            read = session.read(session.run, after)
            after = read["after"] + len(read["events"])
            events = [json.loads(one) for one in read["events"]]
            found += [one["id"] for one in events if one.get("later")]
        assert found == sent
