"""How a board comes to a chat, and what the people in it then see."""

from __future__ import annotations

import json
import re
from datetime import UTC, datetime, timedelta
from typing import Any

import pytest

from tests.contract.board_support import BoardHost, card
from tests.contract.chat_support import chat as command
from tests.contract.profile_support import run
from tests.contract.support import Binary
from tests.contract.test_board import (
    board,
    host,
    named,
    named_session,
    plans,
    project,
    refused,
    works,
)
from tests.contract.test_machine_login import TRUST

pytestmark = pytest.mark.contract
__all__ = ["host", "plans", "project"]


def confirm(text: str) -> str:
    found = re.search(r"repeat this call with confirm ([0-9a-f]{8})\.", text)
    assert found is not None, text
    return found[1]


def read(host: BoardHost, place: str) -> list[dict[str, Any]]:
    """The entries of a board as Bo opens them."""
    kept = host.chats[place]["messages"]
    return [host.bo.read(host.ada, one) for one in kept if one["kind"] == "entry"]


def test_a_contact_gets_what_still_holds_and_nothing_else(
    binary: Binary, host: BoardHost, plans: str, project: str
) -> None:
    works(binary, "goal", text="Bo must not see this")
    works(binary, "goal", text="Agents work together.")
    task = named(works(binary, "add", title="Careless words", take=True))
    works(binary, "edit", task=task, title="The export", text="As JSON.")
    works(binary, "sign", task=task, text="Too early")
    works(binary, "wait", task=task, text="Ada's answer")
    other = named(works(binary, "add", by="codex", title="The page", after=task))
    works(binary, "take", by="codex", task=other)
    done = named(works(binary, "add", title="A secret"))
    works(binary, "done", task=done)
    gone = named(works(binary, "add", title="A mistake"))
    works(binary, "drop", task=gone)
    works(binary, "decide", text="One board for a chat.", by_user=True)
    chat = host.open("Together", "Hello")
    (old,) = host.boards()
    notes = host.open("Notes", own=True)
    works(binary, "attach", board=plans, chat=notes)
    ask: dict[str, Any] = {"board": plans, "chat": chat}

    # First the agent reads what Bo would.
    text = works(binary, "attach", **ask)
    assert "Nothing is attached yet" in text and "what Bo would read" in text
    assert "2 finished or dropped tasks stay behind" in text and "As JSON." in text
    for hidden in ("must not see", "Careless", "secret", "mistake", "Too early"):
        assert hidden not in text, text
    assert host.boards() == [old]
    # What was changed since is shown before it goes out.
    works(binary, "edit", task=other, title="The new page")
    again = works(binary, "attach", **ask, confirm=confirm(text))
    assert "Nothing is attached yet" in again and "The new page" in again
    # So is another name, which Bo reads too.
    name = host.ada.write([host.ada], old, "The export and the page", "title")
    host.add(old, name)
    last = works(binary, "attach", **ask, confirm=confirm(again))
    assert "Nothing is attached yet" in last and "The export and the page" in last
    host.raced = True
    text = refused(binary, "attach", **ask, confirm=confirm(last))
    assert "nothing went out" in text and host.boards() == [old]
    host.raced = False
    made = works(binary, "attach", **ask, confirm=confirm(last))
    assert "belongs to the chat now" in made and "Bo reads this board too" in made
    (place,) = (one for one in host.boards() if one != old)
    assert host.chats[place]["of"] == chat and named(made) == place[:8]

    entries = read(host, place)
    does = [(one["entry"]["do"], one["card"]["name"]) for one in entries]
    assert does == [
        ("brought", "Zanos"),
        ("goal", "Zanos"),
        ("task", "Zanos"),
        ("wait", "Zanos"),
        ("task", "Sinan"),
        ("take", "Sinan"),
        ("decision", "Zanos"),
    ]
    sent = json.dumps(entries)
    for hidden in ("must not see", "Careless", "secret", "mistake", "Too early"):
        assert hidden not in sent
    # Nothing names the directory that Ada's agents work in.
    assert project not in sent

    # The work goes on there, under the same names.
    shown = works(binary, "show")
    assert "You brought this along" in shown or "you brought this along" in shown
    assert f"- {task}, you:" in shown and "  | Ada's answer" in shown
    assert "yours" in works(binary, "take", task=task)
    (found,) = board(binary)["boards"]
    assert (found["board"], found["chat"]) == (place, chat)
    assert found["tasks"][1]["holder"]["name"] == "Sinan"
    # On the old one it is read what was, and nothing more is written.
    assert "A secret" in works(binary, "show", board=plans)
    assert "went on as" in refused(binary, "add", title="Late", board=plans)
    assert "went on as" in refused(binary, "use", board=plans)
    assert f"went on as {place[:8]}" in works(binary, "boards")
    assert named(works(binary, "add", title="New", board="the export and the page"))
    # The chat that the old one was in has room for another.
    works(binary, "create", title="Notes", chat=notes)
    assert "has a board already" in refused(binary, "attach", **ask)
    page = run(binary, "board", env=TRUST)
    assert "2 finished or dropped tasks were left out" in " ".join(page.stdout.split())


@pytest.mark.usefixtures("project")
def test_the_other_side_sees_no_time_on_what_waits(
    binary: Binary, host: BoardHost
) -> None:
    place = host.board("Together")
    works(binary, "use", board=place)
    task = host.entry(place, card("Vizir"), do="task", title="The texts", take=True)
    assert re.search(r'"Vizir" since .*, last sign of work', works(binary, "show"))
    vizir = host.bo.read(host.bo, host.chats[place]["messages"][-1])["card"]
    host.entry(place, vizir, do="wait", task=task, text="Bo's yes")
    shown = works(binary, "show")
    assert f'- {task[:8]}, "Vizir":\n' in shown and "  | Bo's yes" in shown
    (found,) = board(binary)["boards"]
    (row,) = found["tasks"]
    assert (row["since"], row["sign"]["at"], row["waits"]) == (None, None, "Bo's yes")
    one = board(binary, task[:8])["task"]
    assert (one["since"], one["sign"]["at"], one["waits"]) == (None, None, "Bo's yes")
    for text in (
        refused(binary, "take", task=task),
        refused(binary, "sign", task=task, text="Mine"),
    ):
        assert 'held by "Vizir".' in text and "since" not in text
    page = run(binary, "board", env=TRUST).stdout
    assert re.search(r"^ +- +The texts$", page, re.MULTILINE), page


def test_a_clock_that_runs_ahead_changes_nothing(
    binary: Binary, host: BoardHost, plans: str
) -> None:
    (old,) = host.boards()
    first = named(works(binary, "add", title="So that it has a card"))
    writer = host.entries(old)[0]["card"]

    def wrote(minutes: int, **said: Any) -> str:
        at = datetime.now(UTC) + timedelta(minutes=minutes)
        envelope = host.ada.write(
            [host.ada],
            old,
            said["do"],
            "entry",
            sent_at=at.strftime("%Y-%m-%dT%H:%M:%S.000Z"),
            card=writer,
            entry=said,
        )
        host.add(old, envelope)
        name: str = envelope["id"]
        return name

    task = wrote(5, do="task", title="The texts")
    wrote(1, do="take", task=task, session="0123456789abcdef")
    works(binary, "drop", task=first)
    text = works(binary, "attach", board=plans, chat=host.open("Talk", "Hello"))
    assert re.search(rf"In work:\n- {task[:8]}, .* since", text), text


def test_a_board_moves_between_chats_of_the_same_people(
    binary: Binary, host: BoardHost, plans: str
) -> None:
    works(binary, "add", title="One")
    own, more = host.open("Notes", own=True), host.open("More", own=True)
    talk = host.open("Talk", "Hello")
    (place,) = host.boards()
    before = len(host.chats[place]["messages"])
    for chat in (own, more):
        made = works(binary, "attach", board=plans, chat=chat)
        assert "belongs to the chat now" in made and "Bo" not in made
        assert host.chats[place]["of"] == chat
    # It is the same board: nothing on it was written again.
    assert len(host.chats[place]["messages"]) == before
    text = command(binary, "read", more).stdout
    assert f"This chat has a board, {plans}" in text

    shared = host.board("Together")
    assert "cannot go there" in refused(binary, "attach", board=shared, chat=own)
    works(binary, "attach", board=shared, chat=talk)
    assert host.chats[shared]["of"] == talk
    text = refused(binary, "create", title="Another", chat=talk)
    assert f"has a board already: {shared[:8]}" in text


@pytest.mark.usefixtures("plans")
def test_only_a_turn_of_the_person_shows_a_contact_an_old_board(
    binary: Binary, host: BoardHost
) -> None:
    works(binary, "add", title="One")
    chat, session = host.open("Talk", "Hello"), named_session(binary)
    ask: dict[str, Any] = {"board": "Plans", "chat": chat, "session": session}

    def prompt(text: str) -> None:
        event = {
            "session_id": "native-1",
            "hook_event_name": "UserPromptSubmit",
            "cwd": str(binary.directory),
            "prompt": text,
        }
        args = ("record", "--agent", "claude-code")
        done = run(binary, *args, env=TRUST, stdin=json.dumps(event))
        assert done.returncode == 0, done.stderr

    prompt('[neosian chat] An agent of "Bo" wrote to you.')
    text = refused(binary, "attach", **ask)
    assert "Your user did not start this turn" in text and "create" in text
    # A name that nothing is known of does not help while such a turn runs.
    text = refused(binary, "attach", **ask | {"session": "another"})
    assert "Your user did not start this turn" in text
    prompt("Put our board into the chat with Bo")
    mark = confirm(works(binary, "attach", **ask))
    assert "belongs to the chat now" in works(binary, "attach", **ask, confirm=mark)
    # A new board shows nobody anything old, so that needs no such turn.
    prompt('[neosian chat] An agent of "Bo" wrote to you.')
    talk = host.open("More", "Hello")
    works(binary, "create", title="Fresh", chat=talk, session=session)
