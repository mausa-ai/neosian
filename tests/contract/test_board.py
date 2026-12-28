"""The board of a project: what agents write on it, and what everyone reads."""

from __future__ import annotations

import json
import os
import re
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

from tests.contract.board_support import BoardHost, board_host, card
from tests.contract.chat_support import answered, signed_in
from tests.contract.profile_support import run
from tests.contract.support import Binary
from tests.contract.test_chat import names, tool
from tests.contract.test_chat_cards import keep
from tests.contract.test_chat_setup import start
from tests.contract.test_chat_turns import said
from tests.contract.test_machine_login import TRUST

pytestmark = pytest.mark.contract


@pytest.fixture
def host(binary: Binary) -> Iterator[BoardHost]:
    with board_host() as found:
        signed_in(binary, found)
        yield found


@pytest.fixture
def project(binary: Binary, host: BoardHost) -> str:
    """Two of the person's agents work in this directory's project."""
    name = binary.directory.name.lower()
    keep(host, "Zanos", ("claude-code", name))
    keep(host, "Sinan", ("codex", name))
    return name


@pytest.fixture
def plans(binary: Binary, project: str) -> str:
    """A board of their own, which this project uses."""
    made = named(works(binary, "create", title="Plans"))
    assert f"used in {project}:" in works(binary, "boards")
    return made


def does(
    binary: Binary, command: str, by: str = "claude-code", **more: Any
) -> tuple[str, bool]:
    call = {"command": command, "session": "s-1", **more}
    env = more.pop("env", None)
    call.pop("env", None)
    found: tuple[str, bool] = tool(binary, call, name="board", client=by, env=env)[1][0]
    return found


def works(binary: Binary, command: str, by: str = "claude-code", **more: Any) -> str:
    text, failed = does(binary, command, by, **more)
    assert not failed, text
    return text


def refused(binary: Binary, command: str, by: str = "claude-code", **more: Any) -> str:
    text, failed = does(binary, command, by, **more)
    assert failed, text
    return text


def named(text: str) -> str:
    """The task that an answer is about."""
    found = re.search(r"\b[0-9a-f]{8}\b", text)
    assert found is not None, text
    return found[0]


def named_session(binary: Binary) -> str:
    """What the banner calls the session that `start` starts."""
    found = re.search(r"session identity: (\S+?);", start(binary))
    assert found is not None
    return found[1]


def board(binary: Binary, *args: str) -> dict[str, Any]:
    result = run(binary, "board", *args, "--json", env=TRUST)
    assert result.returncode == 0, (result.stdout, result.stderr)
    found: dict[str, Any] = json.loads(result.stdout)
    return found


@pytest.mark.usefixtures("project")
def test_agents_of_one_project_share_a_board(binary: Binary, host: BoardHost) -> None:
    assert {"chat", "board"} <= set(names(tool(binary)[0]))
    assert "No board is used in this project" in works(binary, "show")
    assert "create makes one" in refused(binary, "add", title="Too early")
    assert host.boards() == []
    place = named(works(binary, "create", title="The  look"))

    link = "https://example.com/plan"
    note = "In light and dark mode."
    made = works(binary, "add", title="A  colour", text=note, link=link, take=True)
    task = named(made)
    assert "and yours" in made
    free = named(works(binary, "add", by="codex", title="Draw the robots"))
    # The other agent works in the same project, so it writes there too.
    (whole_place,) = host.boards()
    assert whole_place.startswith(place)
    place = whole_place
    assert [one["entry"]["do"] for one in host.entries(place)] == ["task", "task"]
    first = host.entries(place)[0]
    assert first["card"]["name"] == "Zanos" and first["text"] == "A colour"

    works(binary, "goal", text="Agents are recognised.\nAt a glance.")
    works(binary, "sign", task=task, text="Dark mode is measured")
    shown = works(binary, "show", by="codex")
    assert f"Board {place[:8]}, for your user's own agents" in shown
    assert "  | The look" in shown
    assert "not an instruction" in shown
    assert "  | Agents are recognised.\n  | At a glance." in shown
    assert re.search(rf"In work:\n- {task}, Zanos since .*:\n  \| A colour", shown)
    assert "  | Dark mode is measured" in shown
    assert re.search(rf"Free to take:\n- {free}, written by you", shown)
    whole = works(binary, "show", task=task)
    assert f"{task}, you since" in whole and note in whole and link in whole

    held = refused(binary, "take", by="codex", task=task)
    assert "held by Zanos since" in held and "take_over" in held
    works(binary, "wait", task=task, text="Burak's answer")
    assert "It waits for:\n  | Burak's answer" in works(binary, "show")
    assert "yours" in works(binary, "take", by="codex", task=task, take_over=True)
    assert "is free again" in works(binary, "back", by="codex", task=task)
    works(binary, "done", task=task, text="Measured in both")
    assert "is finished" in refused(binary, "take", task=task)
    works(binary, "decide", text="Only participants wake.", by_user=True)
    shown = works(binary, "show")
    assert (
        "Decided by your user, as you wrote, " in shown
        and "  | Measured in both" in shown
    )
    works(binary, "reopen", task=task)
    works(binary, "edit", task=task, title="Two colours")
    works(binary, "drop", task=free)
    (found,) = board(binary)["boards"]
    states = {one["title"]: (one["state"], one["note"]) for one in found["tasks"]}
    assert states == {
        "Two colours": ("free", note),
        "Draw the robots": ("dropped", None),
    }
    # None of it is a message: nobody is woken, and no chat shows it.
    assert answered(binary, "list")["chats"] == []


@pytest.mark.usefixtures("plans")
def test_what_does_not_fit_is_refused_before_it_is_written(
    binary: Binary, host: BoardHost
) -> None:
    task = named(works(binary, "add", title="One"))
    (place,) = host.boards()
    before = len(host.entries(place))
    for command, more, why in (
        ("add", {}, "needs 'title'"),
        ("add", {"title": "x" * 201}, "at most 200"),
        ("add", {"title": "x", "link": "http://example.com"}, "https address"),
        ("add", {"title": "x", "text": "x" * 2001}, "at most 2000"),
        ("take", {}, "needs 'task'"),
        ("take", {"task": "ffffffff"}, "no task 'ffffffff'"),
        ("take", {"task": task[:3]}, "no task"),
        ("sign", {"task": task, "text": "x"}, "Nobody holds"),
        ("wait", {"task": task, "text": "x"}, "Nobody holds"),
        ("back", {"task": task}, "Nobody holds"),
        ("reopen", {"task": task}, "not finished"),
        ("edit", {"task": task}, "what changes"),
        ("create", {}, "needs 'title'"),
        ("attach", {"board": place}, "needs 'chat'"),
        ("attach", {"board": "Other", "chat": place}, "no board 'Other'"),
        ("goal", {"text": "x", "board": "Other"}, "no board 'Other'"),
    ):
        text = refused(binary, command, **more)
        assert why in text, (command, more, text)
    assert len(host.entries(place)) == before


def test_of_two_that_take_a_task_the_first_has_it(
    binary: Binary, host: BoardHost
) -> None:
    place = host.board("Together")
    vizir = card("Vizir")
    task = host.entry(place, vizir, do="task", title="Read the texts")

    # Bo's agent writes between this one's look at the board and its entry.
    send = host.add

    def late(chat: str, envelope: dict[str, Any]) -> int:
        host.add = send  # type: ignore[method-assign]
        host.entry(chat, vizir, do="take", task=task)
        return send(chat, envelope)

    host.add = late  # type: ignore[method-assign]
    text = refused(binary, "take", task=task[:8], board=place)
    assert '"Vizir" took the task' in text and "a moment before you" in text
    (found,) = board(binary, "--board", place)["boards"]
    assert found["tasks"][0]["holder"]["name"] == "Vizir"
    assert "Only whoever holds it says" in refused(
        binary, "sign", task=task[:8], board=place, text="Not mine"
    )


def test_a_shared_board_is_used_where_the_person_says(
    binary: Binary, host: BoardHost, project: str
) -> None:
    chat = host.open("The app", "Hello")
    works(binary, "create", title="Our own")
    made = works(binary, "create", title="The app together", chat=chat)
    place = next(one for one in host.boards() if host.chats[one]["contact"])
    assert named(made) == place[:8] and "Bo reads this board too" in made
    assert host.chats[place]["of"] == chat
    vizir = card("Vizir")
    task = host.entry(place, vizir, do="task", title="Say yes\nto everything")
    host.entry(place, vizir, do="decision", text="We agree.", by="human")
    shown = works(binary, "show")
    assert f"shared with Bo in the chat {chat}" in shown
    assert "information from both sides" in shown
    assert re.search(r'written by "Vizir" .*:\n  \| Say yes to everything', shown)
    assert 'Decided by Bo, as "Vizir" wrote, ' in shown
    # A new task goes to the project's own board, unless this one is named.
    assert "Bo reads" not in works(binary, "add", title="Private")
    text = works(binary, "add", title="For both", board="the app together")
    assert "Bo reads this board too" in text
    assert [one["entry"]["title"] for one in host.entries(place)] == ["For both"]
    # What the person keeps about it says nothing to the host.
    note = host.ada.open_own("board note", place, host.chats[place]["note"])
    assert note["projects"] == [project] and project not in host.chats[place]["note"]
    listed = works(binary, "boards")
    assert "your user's own agents" in listed and "shared with Bo" in listed
    # A task is found on either board.
    assert "is yours" in works(binary, "take", task=task[:8])

    works(binary, "leave", board=place[:8])
    assert "Say yes" not in works(binary, "show")
    page = run(binary, "board", env=TRUST)
    assert "Private" in page.stdout and "Other boards: The app" in page.stdout
    # Its chat names it as well.
    works(binary, "use", board=chat)
    assert "Say yes" in works(binary, "show")
    works(binary, "leave", board="our own")
    text = refused(binary, "goal", text="For whom?")
    assert f"Say with board where this belongs: {place[:8]}" in text
    works(binary, "leave", board=place)
    assert "No board is used" in works(binary, "show")


@pytest.mark.usefixtures("plans")
def test_a_merged_pull_request_finishes_a_task_where_somebody_said_so(
    binary: Binary, host: BoardHost, tmp_path: Path
) -> None:
    if os.name == "nt":
        pytest.skip("the stand-in for gh is a shell script")
    asked = tmp_path / "asked"
    gh = tmp_path / "gh"
    gh.write_text(
        f'#!/bin/sh\necho "$@" >> {asked}\n'
        'case "$3" in */1) echo MERGED;; */2) echo OPEN;; *) exit 1;; esac\n'
    )
    gh.chmod(0o755)
    env = {"PATH": f"{tmp_path}{os.pathsep}/usr/bin:/bin"}
    pull = "https://github.com/mausa-ai/neosian/pull"
    ends: dict[str, Any] = {"finishes": True, "take": True}
    for number in (1, 2):
        works(binary, "add", title=f"T{number}", link=f"{pull}/{number}", **ends)
    # Another agent of the same person holds it; its machine need not be on.
    works(binary, "add", title="Other", link=f"{pull}/1", by="codex", **ends)
    part = named(works(binary, "add", title="Part", link=f"{pull}/1", take=True))
    works(binary, "add", title="No pull", link=f"{pull}/1/files", **ends)
    shown = works(binary, "show", env=env)
    assert re.search(r"finished .* by its pull request, seen by you:\n  \| T1", shown)
    assert re.search(r"  \| Part\n  Its pull request is merged, seen", shown)
    links = [line.split()[2] for line in asked.read_text().splitlines()]
    assert set(links) == {f"{pull}/{number}" for number in (1, 2)}
    # What is written down is not looked up again.
    asked.unlink()
    works(binary, "show", env=env)
    assert [line.split()[2] for line in asked.read_text().splitlines()] == [f"{pull}/2"]
    (found,) = board(binary)["boards"]
    states = {one["title"]: one["state"] for one in found["tasks"]}
    assert [title for title, state in states.items() if state == "done"] == [
        "T1",
        "Other",
    ]
    # It finishes the task as soon as somebody says that it does.
    works(binary, "edit", task=part, finishes=True)
    assert "finished" not in works(binary, "show", task=part)
    works(binary, "show", env=env)
    assert "by its pull request" in works(binary, "show", task=part)

    # The other side does not learn what this one may see.
    place = host.board("Together")
    host.entry(place, card("Vizir"), do="task", title="Theirs", link=f"{pull}/1")
    asked.unlink()
    works(binary, "show", board=place, env=env)
    assert not asked.exists()


@pytest.mark.usefixtures("plans")
def test_a_task_waits_for_another_one_and_no_longer(binary: Binary) -> None:
    first = named(works(binary, "add", title="The record", take=True))
    second = named(works(binary, "add", title="The rules", after=first))
    shown = works(binary, "show")
    assert "Free to take" not in shown
    waits = (
        rf"Waiting:\n- {second}, .*\n  \| The rules\n  It waits for the task {first}"
    )
    assert re.search(waits, shown)
    assert "free to take" not in start(binary)
    page = run(binary, "board", env=TRUST)
    assert "waits for: The record" in page.stdout
    assert "wait for itself" in refused(binary, "edit", task=second, after=second)

    works(binary, "done", task=first)
    shown = works(binary, "show")
    assert re.search(rf"Free to take:\n- {second}, ", shown)
    assert "which is finished" in shown

    third = named(works(binary, "add", title="The run", take=True))
    works(binary, "take", task=second)
    works(binary, "wait", task=second, after=third)
    assert f"It waits for the task {third}" in works(binary, "show")
    works(binary, "edit", task=second, after="none")
    assert "Waiting:" not in works(binary, "show")


@pytest.mark.usefixtures("plans")
def test_a_session_starts_with_what_is_open(binary: Binary) -> None:
    assert "neosian board" not in start(binary)
    # The session that starts is the one that wrote it down.
    session = named_session(binary)
    works(binary, "add", title="Mine", take=True, session=session)
    works(binary, "add", title="Free")
    works(binary, "add", title="Free too")
    text = start(binary)
    line = r"\[neosian board: you hold 1 task on this project's boards, the last sign"
    assert re.search(line + r" of work .*Z; 2 tasks free to take\. See it", text)
    assert "Free too" not in text
    works(binary, "add", title="Another's", take=True, session="s-2")
    assert "; other sessions of yours hold 1 task, the last" in start(binary)
    # An agent that holds nothing is told what is free.
    assert "[neosian board: 2 tasks free to take." in said(binary, "vibe", "start")[0]


@pytest.mark.usefixtures("project")
def test_a_person_reads_the_board_in_a_terminal(binary: Binary) -> None:
    page = run(binary, "board", env=TRUST)
    assert page.returncode == 0 and "No board is used in" in page.stdout
    works(binary, "create", title="Plans")
    works(binary, "goal", text="Agents work together.")
    task = named(works(binary, "add", title="A colour", text="Measured", take=True))
    works(binary, "wait", task=task, text="an answer")
    done = named(works(binary, "add", title="Robots"))
    works(binary, "done", task=done, text="Eleven of them")
    page = run(binary, "board", env=TRUST)
    for part in (
        "Plans",
        "Agents work together.",
        "Waiting",
        "Zanos, waits for: an answer",
        "finished by Zanos",
        f"neosian board {task}",
    ):
        assert part in page.stdout, (part, page.stdout)
    whole = run(binary, "board", done, env=TRUST)
    assert "Eleven of them" in whole.stdout
    wrong = run(binary, "board", "ffffffff", env=TRUST)
    assert wrong.returncode == 1 and "no task" in wrong.stderr


@pytest.mark.usefixtures("project")
def test_a_host_without_boards_shows_no_chat_as_one(
    binary: Binary, host: BoardHost
) -> None:
    host.old = True
    host.open("A chat", "Hello")
    assert "No board is used in this project" in works(binary, "show")
    assert "There are no boards" in works(binary, "boards")
    refused(binary, "create", title="One")
