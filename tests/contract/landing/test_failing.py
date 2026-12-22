"""A turn its store keeps failing on (an addition to DESIGN §40.54 items
17.3, 17.4 and 17.6). Turns are queued for a URL by the real Stop hook and
landed by `neosian record-land` in the foreground through a forwarding stub
that answers 500 to one turn's requests, or to every request. A turn that
failed is tried after the other conversations, so it delays none of them
past the next run. It is held `failing` only after five failures, an hour
and proof that the store takes turns: another conversation's turn landed in
the same run, or the conversation's next turn landed in its place. An
outage holds nothing, however long. A turn whose seal was in flight is held
as maybe stored, and a retry sends a held turn again. The hour is made by
rewriting the count and the time in the state the lander wrote; a state
without them is the state every release before wrote."""

from __future__ import annotations

import json
import sys
from collections.abc import Iterator
from datetime import UTC, datetime, timedelta
from typing import Any

import pytest

from tests.contract.landing.conftest import Hold, Serve
from tests.contract.landing.lander import (
    draft_id,
    enable,
    held as reason,
    land,
    opening,
    pending,
    prompts,
    queue,
    served_root,
    state,
)
from tests.contract.landing.stub import Rule, Stub, forwarding
from tests.contract.landing.test_destination import backdate, stamp, wait_over
from tests.contract.landing.test_held import held, held_file, text
from tests.contract.landing.test_notices import kept, start, status
from tests.contract.support import Binary, Server

pytestmark = pytest.mark.skipif(sys.platform == "win32", reason="flock interoperation")
WRITE = "conversation/write_records"
POISON, OTHER = "failing-a-poison", "failing-b-other"


@pytest.fixture
def remote(binary: Binary, port: int, serve_on: Serve) -> Iterator[tuple[Server, Stub]]:
    enable(binary, served_root(binary))
    with serve_on(port) as server, forwarding(server.url) as stub:
        yield server, stub


def poison(stub: Stub, conversation: str, draft: str | None = None) -> None:
    """Every request of `conversation`'s turns, or of its `draft` alone, is
    answered 500 from now on."""

    def aimed(exchange: Any) -> bool:
        if exchange.route != WRITE or exchange.body["conversation_id"] != conversation:
            return False
        return draft is None or exchange.body["draft"] == draft

    stub.add(
        Rule(when=aimed, kind="answer", status=500, body="statement timeout", times=999)
    )


def aged(
    binary: Binary, session: str, n: int, failed: int, hours: float, **more: Any
) -> str:
    """Turn `n`'s state rewritten as one that failed `failed` times, the
    first `hours` ago; returns that time."""
    path = binary.home / "spool" / "pending" / session / f"{n}.state"
    since = stamp(datetime.now(UTC) - timedelta(hours=hours))
    value = json.loads(path.read_text()) | more
    value |= {"failed": failed, "failing_since": since}
    path.write_text(json.dumps(value, separators=(",", ":")) + "\n")
    return since


def again(binary: Binary, stub: Stub) -> Any:
    """The next run, once the destination's wait is over."""
    backdate(binary, wait_over)
    stub.next_run()
    return land(binary)


def asked(stub: Stub, run: int) -> list[str]:
    """The conversations a run wrote to, in the order it first did."""
    seen: list[str] = []
    for exchange in stub.records():
        name = exchange.body["conversation_id"]
        if exchange.run == run and name not in seen:
            seen.append(name)
    return seen


def test_a_turn_that_failed_no_longer_delays_another_conversation_past_the_next_run(
    binary: Binary, hold_lock: Hold, remote: tuple[Server, Stub]
) -> None:
    server, stub = remote
    n = queue(binary, hold_lock, stub.url, POISON, "poison")
    queue(binary, hold_lock, stub.url, OTHER, "fine")
    poison(stub, POISON)
    # A state as every release before wrote it: neither key.
    assert not {"failed", "failing_since"} & set(state(binary, POISON, n))
    first = land(binary)
    assert (first["landed"], first["skipped"]) == (0, [OTHER])
    counted = state(binary, POISON, n)
    assert counted["failed"] == 1 and counted["failing_since"] <= stamp(
        datetime.now(UTC)
    )
    assert "failed" not in state(binary, OTHER, 1)
    # The next run lands the other conversation before it tries the turn
    # that failed, though that one's name sorts first.
    queue(binary, hold_lock, stub.url, "failing-c-late", "late")
    second = again(binary, stub)
    assert (second["landed"], second["held"]) == (2, 0)
    assert asked(stub, 1) == [OTHER, "failing-c-late", POISON]
    assert prompts(server, OTHER) == ["fine"]
    assert [entry["conversation_id"] for entry in second["stopped"]] == [POISON]
    again_counted = state(binary, POISON, n)
    assert (again_counted["failed"], again_counted["failing_since"]) == (
        2,
        counted["failing_since"],
    )


def test_a_turn_is_held_only_after_five_failures_an_hour_and_another_turn_landed(
    binary: Binary, hold_lock: Hold, remote: tuple[Server, Stub]
) -> None:
    server, stub = remote
    n = queue(binary, hold_lock, stub.url, POISON, "poison")
    poison(stub, POISON)
    assert land(binary)["held"] == 0

    def run(failed: int, hours: float, other: str | None) -> tuple[Any, str]:
        since = aged(binary, POISON, n, failed, hours)
        if other is not None:
            queue(binary, hold_lock, stub.url, OTHER, other)
        return again(binary, stub), since

    # Five failures and two hours, but no other turn landed in the run.
    alone, _ = run(4, 2, None)
    assert (alone["landed"], alone["held"]) == (0, 0)
    # Another turn landed, but the first failure is half an hour old.
    young, _ = run(8, 0.5, "one")
    assert (young["landed"], young["held"]) == (1, 0)
    # Another turn landed, but this is the fourth failure.
    few, _ = run(3, 2, "two")
    assert (few["landed"], few["held"]) == (1, 0)
    assert pending(binary, POISON) == [n]
    # All three: held, with what happened and the last status.
    summary, since = run(4, 2, "three")
    assert (summary["landed"], summary["held"], summary["stopped"]) == (1, 1, [])
    assert pending(binary, POISON) == []
    told = (
        f"the store failed on this turn 5 times since {since} while it took other "
        "turns; the last time: status 500, the destination answered 500: "
        "statement timeout"
    )
    assert reason(binary, POISON, n) == {
        "reason": "failing",
        "status": 500,
        "code": None,
        "message": told,
    }
    name = f"{POISON}/{n}"
    (row,) = held(binary)[1]["held"]
    assert (row["id"], row["reason"], row["status"], row["message"]) == (
        name,
        "failing",
        500,
        told,
    )
    assert text(binary)[1].endswith(f"failing (500): {told}")
    # It is told as any held turn is: once at a session start, and in status.
    host = stub.url.split("://", 1)[1]
    notices, _ = start(binary, stub.url)
    assert notices == [
        f"Not recorded to {host} and held on this machine: "
        f"{kept([held_file(binary, name)])} (failing). "
        "`neosian record held` lists held turns."
    ]
    report, _ = status(binary)
    assert [place["held"]["turns"] for place in report["destinations"]] == [1]
    # A retry sends it again, its failures counted anew.
    stub.rules.clear()
    assert held(binary, "--retry", name)[0] == 0
    (back,) = pending(binary, POISON)
    assert not {"failed", "failing_since"} & set(state(binary, POISON, back))
    assert land(binary)["landed"] == 1
    assert prompts(server, POISON) == ["poison"]
    assert prompts(server, OTHER) == ["one", "two", "three"]


@pytest.mark.parametrize("kind", ["answer", "cut"])
def test_an_outage_of_days_holds_nothing_and_every_turn_lands_in_order_afterwards(
    binary: Binary, hold_lock: Hold, remote: tuple[Server, Stub], kind: str
) -> None:
    server, stub = remote
    for session in (POISON, OTHER):
        for prompt in ("one", "two"):
            queue(binary, hold_lock, stub.url, session, prompt)
    stub.add(
        Rule(
            when=lambda e: e.route == WRITE,
            kind=kind,
            status=503,
            body="down",
            times=999,
        )
    )
    assert land(binary)["held"] == 0
    for _ in range(3):
        # Every turn has failed forty times over three days.
        for session in (POISON, OTHER):
            for n in pending(binary, session):
                aged(binary, session, n, 40, 72)
        summary = again(binary, stub)
        assert (summary["landed"], summary["held"]) == (0, 0)
        assert (pending(binary, POISON), pending(binary, OTHER)) == ([1, 2], [1, 2])
    assert not (binary.home / "spool" / "held").exists()
    stub.rules.clear()
    assert again(binary, stub)["landed"] == 4
    assert prompts(server, POISON) == prompts(server, OTHER) == ["one", "two"]


def test_a_failing_turn_is_held_once_the_next_turn_of_its_conversation_lands(
    binary: Binary, hold_lock: Hold, remote: tuple[Server, Stub]
) -> None:
    server, stub = remote
    n = queue(binary, hold_lock, stub.url, POISON, "poison")
    queue(binary, hold_lock, stub.url, POISON, "fine")
    queue(binary, hold_lock, stub.url, POISON, "last")
    first = draft_id(POISON, opening(binary, POISON, n))
    poison(stub, POISON, first)
    # Before it is due the order stays: nothing of a later turn is sent.
    aged(binary, POISON, n, 3, 2)
    early = land(binary)
    assert (early["landed"], early["held"]) == (0, 0)
    assert {e.body["draft"] for e in stub.records()} == {first}
    # Due: the next turn is tried in its place and lands, so it is held and
    # the rest of the conversation goes on.
    summary = again(binary, stub)
    assert (summary["landed"], summary["held"], summary["stopped"]) == (2, 1, [])
    assert reason(binary, POISON, n)["reason"] == "failing"
    assert prompts(server, POISON) == ["fine", "last"]


def test_a_failing_turn_whose_seal_was_in_flight_is_held_as_maybe_stored(
    binary: Binary, hold_lock: Hold, remote: tuple[Server, Stub]
) -> None:
    server, stub = remote
    n = queue(binary, hold_lock, stub.url, POISON, "poison")
    queue(binary, hold_lock, stub.url, POISON, "fine")
    poison(stub, POISON, draft_id(POISON, opening(binary, POISON, n)))
    aged(binary, POISON, n, 4, 2, sealing=True)
    summary = land(binary)
    assert (summary["landed"], summary["held"]) == (1, 1)
    said = reason(binary, POISON, n)
    assert (said["reason"], said["may_be_stored"]) == ("failing", True)
    assert "; its seal was sent, so the store may hold it already; " in said["message"]
    # Only a retry that allows a duplicate puts it back.
    name = f"{POISON}/{n}"
    (row,) = held(binary, "--retry", name)[1]["turns"]
    assert row["outcome"] == "may_be_stored" and "--allow-duplicate" in row["why"]
    assert "its seal was sent before the store failed on it" in row["why"]
    assert held_file(binary, name).is_file()
    stub.rules.clear()
    assert held(binary, "--retry", name, "--allow-duplicate")[0] == 0
    assert land(binary)["landed"] == 1
    assert prompts(server, POISON) == ["fine", "poison"]
