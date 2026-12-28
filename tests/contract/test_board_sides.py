"""What one session, agent or side can do to the work of another on a board."""

from __future__ import annotations

import uuid
from typing import Any

import pytest

from tests.contract.board_support import BoardHost, card
from tests.contract.support import Binary
from tests.contract.test_board import (
    board,
    host,
    named,
    plans,
    project,
    refused,
    works,
)
from tests.contract.test_chat_setup import start

pytestmark = pytest.mark.contract
__all__ = ["host", "plans", "project"]


def before_the_next(host: BoardHost, act: Any) -> None:
    """Do something between this machine's look at a board and its entry."""
    send = host.add

    def late(chat: str, envelope: dict[str, Any]) -> int:
        host.add = send  # type: ignore[method-assign]
        act()
        return send(chat, envelope)

    host.add = late  # type: ignore[method-assign]


@pytest.mark.usefixtures("plans")
def test_a_task_belongs_to_one_session_of_an_agent(
    binary: Binary, host: BoardHost
) -> None:
    task = named(works(binary, "add", title="The export", take=True))
    second: dict[str, Any] = {"task": task, "session": "s-2"}
    text = refused(binary, "take", **second)
    assert "held by another session of yours since" in text and "take_over" in text
    for command in ("sign", "wait"):
        text = refused(binary, command, **second, text="Not mine to say")
        assert "Only whoever holds it says" in text, text
    assert "take_over" in refused(binary, "back", **second)
    shown = works(binary, "show", session="s-2")
    assert f"- {task}, another session of yours since" in shown
    assert f"- {task}, you since" in works(binary, "show")

    # Taken over a moment before the first one writes that it goes on.
    before_the_next(host, lambda: works(binary, "take", **second, take_over=True))
    text = refused(binary, "sign", task=task, text="Half of it")
    assert "another session of yours took the task" in text
    before_the_next(host, lambda: works(binary, "take", task=task, take_over=True))
    assert "took the task" in refused(binary, "back", **second)
    (found,) = board(binary)["boards"]
    assert found["tasks"][0]["state"] == "held"
    # No session is named to anyone: it is a mark.
    (place,) = host.boards()
    marks = {one["entry"]["session"] for one in host.entries(place)}
    assert len(marks) == 2 and not marks & {"s-1", "s-2"}


def test_a_contact_speaks_for_their_side_alone(
    binary: Binary, host: BoardHost, project: str
) -> None:
    place = host.board("Together")
    works(binary, "use", board=place)
    vizir, pull = card("Vizir"), "https://github.com/mausa-ai/neosian/pull/1"
    ours: dict[str, Any] = {"board": place, "link": pull, "finishes": True}
    task = named(works(binary, "add", title="Ours", take=True, **ours))
    whole = board(binary, "--board", place)["boards"][0]["tasks"][0]["id"]
    host.entry(place, vizir, do="merged", task=whole, link=pull)
    host.entry(place, vizir, do="back", task=whole)
    host.entry(place, vizir, do="take", task=whole)
    assert "you since" in works(binary, "show", task=task)

    # Their link is not looked up from here because somebody asks for it.
    theirs = host.entry(place, vizir, do="task", title="Theirs", link=pull)
    text = refused(binary, "edit", task=theirs[:8], finishes=True)
    assert "written by the other side" in text
    # What they wrote is no work that waits for this person's agents.
    assert "free to take" not in start(binary)
    works(binary, "create", title="Plans")
    works(binary, "add", title="Own")
    assert "1 task free to take" in start(binary)

    # What they take off the board does not go unseen.
    host.entry(place, vizir, do="drop", task=whole)
    shown = works(binary, "show")
    assert f'- {task}, dropped by "Vizir" ' in shown
    assert project in works(binary, "boards")


@pytest.mark.usefixtures("project")
def test_two_tasks_of_one_beginning_are_named_in_full(
    binary: Binary, host: BoardHost, monkeypatch: pytest.MonkeyPatch
) -> None:
    place = host.board("Together")
    works(binary, "use", board=place)
    first = host.entry(place, card("Vizir"), do="task", title="First")
    same = uuid.UUID(first[:8] + uuid.uuid4().hex[8:])
    monkeypatch.setattr(uuid, "uuid4", lambda: same)
    second = host.entry(place, {"name": "V", "id": first}, do="task", title="Second")
    monkeypatch.undo()
    assert second != first and second[:8] == first[:8]
    text = refused(binary, "take", task=first[:8])
    assert first in text and second in text
    assert "yours" in works(binary, "take", task=second)


@pytest.mark.usefixtures("plans")
def test_what_arrived_is_not_written_a_second_time(
    binary: Binary, host: BoardHost
) -> None:
    works(binary, "add", title="One")
    (place,) = host.boards()
    host.silent = True
    text = refused(binary, "add", title="Two")
    assert "This is written" in text and "Do not write it a second time" in text
    host.silent = host.unheard = False
    titles = [one["entry"]["title"] for one in host.entries(place)]
    assert titles == ["One", "Two"]

    host.ahead = 5_000
    assert "This board is full" in refused(binary, "add", title="Three")
    assert len(host.entries(place)) == 2


@pytest.mark.usefixtures("plans")
def test_a_board_is_found_however_many_there_are(
    binary: Binary, host: BoardHost
) -> None:
    for number in range(5):
        host.board(f"Board {number}")
    works(binary, "add", title="On the own one")
    host.listed = 2
    assert "On the own one" in works(binary, "show")
    assert works(binary, "boards").count("shared with Bo") == 5
