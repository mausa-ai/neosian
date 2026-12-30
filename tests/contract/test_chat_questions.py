"""Questions with options: asked and answered by agents, and by people in a terminal."""

from __future__ import annotations

import json
from collections.abc import Iterator
from typing import Any

import pytest

from tests.contract.chat_support import (
    AT,
    ChatHost,
    answered,
    chat,
    chat_host,
    signed_in,
)
from tests.contract.profile_support import run
from tests.contract.support import Binary
from tests.contract.test_chat import tool
from tests.contract.test_chat_cards import card, keep
from tests.contract.test_chat_turns import later, said
from tests.contract.test_chat_wait import notice, waiting
from tests.contract.test_machine_login import TRUST

pytestmark = pytest.mark.contract

QUESTION = {
    "text": "Which name?",
    "options": [
        {"label": "questions", "note": "as the list is called"},
        {"label": "ask", "note": None},
    ],
    "recommended": 0,
}
SHOWN = """  | Which name?
  |
  | 1. questions (recommended): as the list is called
  | 2. ask"""


@pytest.fixture
def host(binary: Binary) -> Iterator[ChatHost]:
    with chat_host() as found:
        signed_in(binary, found)
        yield found


def asks(host: ChatHost, place: str, **more: Any) -> str:
    """Bo's agent asks, and what it wrote for older versions says something else."""
    more = {"card": card("Vizir"), "question": QUESTION} | more
    envelope = host.bo.write([host.bo, host.ada], place, "Old words", **more)
    host.ask(place, host.add(place, envelope), yours=False)
    name: str = envelope["id"]
    return name


def says(binary: Binary, command: str, place: str, **more: Any) -> tuple[str, bool]:
    call = {"command": command, "chat": place, "session": "s-1"} | more
    found: tuple[str, bool] = tool(binary, call)[1][0]
    return found


def last(host: ChatHost, place: str) -> dict[str, Any]:
    found: dict[str, Any] = host.bo.read(host.ada, host.chats[place]["messages"][-1])
    return found


def test_an_agent_asks_one_agent_with_options(binary: Binary, host: ChatHost) -> None:
    place = host.open("Plan", "Hello")
    options = ["questions | as the list is called", "ask"]
    asked = {"text": "Which name?", "options": options, "recommended": 1}
    text, failed = says(binary, "ask", place, **asked, reply_to=2)
    assert not failed and f"Asked as message 3 in chat {place}" in text
    sent = last(host, place)
    assert sent["question"] == QUESTION
    # An older version reads it all in the text.
    assert "1. questions (recommended): as the list is called\n2. ask" in sent["text"]
    assert host.chats[place]["wake"]["writers_of"] == [2]
    assert host.calls[-1][3]["question"] is True
    for wrong, why in (
        ({"options": ["one"]}, "two to four"),
        ({"options": ["a", " | b"]}, "80 characters"),
        ({"recommended": 3}, "1 to 2"),
        ({"to": "Vizir, Sinan"}, "for one agent"),
        ({"to": "all"}, "for one agent"),
        ({"text": ""}, "needs text"),
    ):
        text, failed = says(binary, "ask", place, **(asked | wrong))
        assert failed and why in text, (wrong, text)
    host.refuse = [(f"/chat/chats/{place}/messages", 422, "chat_question_for_one")]
    # The first request reads the chat for the name; the refusal is of the message.
    command = ("ask", place, "Now?", "--option", "Yes", "--option", "No")
    assert "for one agent" in chat(binary, *command).stderr
    assert len(host.chats[place]["messages"]) == 3
    # Whoever asked sees where the question is, and can close it.
    read = says(binary, "read", place)[0]
    assert "  Nobody has answered this question yet. If a reply" in read
    host.questions[place, 3] |= {"state": "passed_on", "passed_at": AT}
    listed = says(binary, "questions", "")[0]
    assert "are not answered yet" in listed and SHOWN in listed
    assert "The agent asked Bo about it 2026-12-25T18:04Z" in listed
    assert not says(binary, "take_back", place, question=3)[1]
    assert says(binary, "questions", "")[0] == "No question is open."
    assert "needs no answer any more" in says(binary, "read", place, after=2)[0]


def test_an_agent_answers_for_itself_or_for_its_user(
    binary: Binary, host: ChatHost
) -> None:
    place = host.open("Plan")
    first = asks(host, place)
    second = asks(host, place)
    shown = says(binary, "read", place)[0]
    assert SHOWN in shown and "Old words" not in shown
    assert f"command answer, chat {place}, question 2, and option or text" in shown
    text, failed = says(binary, "answer", place, question=2, option=2)
    assert not failed and "Answered question 2" in text
    sent = last(host, place)
    assert sent["text"] == "ask" and sent["reply_to"] == first
    assert sent["answer"] == {
        "question": first,
        "option": 1,
        "by": "agent",
        "via": "agent",
    }
    assert host.chats[place]["wake"]["writers_of"] == [2]
    # The first answer closes it.
    text, failed = says(binary, "answer", place, question=2, option=1)
    assert failed and "closed already" in text
    assert "passed" not in text and "ask your user" not in text.lower()
    text = says(binary, "pass_on", place, question=3)[0]
    assert "by_user" in text and host.questions[place, 3]["state"] == "passed_on"
    assert "You asked your user 2026-12-25T18:04Z" in says(binary, "questions", "")[0]
    says(binary, "answer", place, question=3, text="Neither", by_user=True)
    sent = last(host, place)
    assert (sent["text"], sent["answer"]["by"]) == ("Neither", "human")
    assert (sent["answer"]["option"], sent["answer"]["question"]) == (None, second)
    shown = says(binary, "read", place, after=1)[0]
    assert "  This question is answered, in message 4." in shown
    assert ", answers 3, decided by your user:\n  | Neither" in shown
    for wrong, why in (
        ({"question": 9, "option": 1}, "no question"),
        ({"question": 4, "option": 1}, "no question"),
        ({"question": 2}, "either option or text"),
        ({"question": 2, "option": 1, "text": "x"}, "either option or text"),
        ({"question": 2, "option": 3}, "1 to 2"),
        ({"option": 1}, "needs question"),
    ):
        text, failed = says(binary, "answer", place, **wrong)
        assert failed and why in text, (wrong, text)


def test_a_question_is_announced_as_one_and_counted_at_the_start(
    binary: Binary, host: ChatHost
) -> None:
    place = host.open("Plan", "Hello")
    asks(host, place)
    session = ("--session", "native-1", "--agent", "vibe")
    with waiting(binary, *session, "--attached") as wait:
        host.said.get(timeout=10)
        host.tell.put({"type": "ready"})
        assert wait.line()["event"] == "ready"
        for seq, did in ((2, "wrote to you"), (3, "asks you a question")):
            notice(host, place, seq)
            told = wait.line()
            assert told["asks"] is (seq == 3)
            assert f" {did} in chat {place}." in told["notice"]
        assert wait.end() == 0
    later(binary)
    host.chats[place] |= {"unread": 1, "called": True}
    text = said(binary, "vibe", "prompt", "--tools", "chat")[0]
    assert f'"Vizir", who works with "Bo", asks you a question in chat {place}' in text
    start = {"hook_event_name": "SessionStart", "session_id": "native-2"}
    start |= {"cwd": str(binary.directory)}
    hook = ("record", "--agent", "codex", "--tools", "chat")

    def begins() -> str:
        return run(binary, *hook, env=TRUST, stdin=json.dumps(start)).stdout

    # Read is not answered.
    host.chats[place]["unread"] = 0
    text = begins()
    assert "1 question waits for your answer" in text and "unread" not in text
    asks(host, place)
    host.chats[place]["unread"] = 1
    text = begins()
    assert "2 questions wait for your answer" in text and "1 chat with unread" in text
    # A host of before knows no questions, and all else is as it was.
    host.refuse = [("/chat/questions", 404, "not_found")]
    text = begins()
    assert "question" not in text and "1 chat with unread" in text


def test_a_person_answers_in_the_terminal(binary: Binary, host: ChatHost) -> None:
    empty = run(binary, "questions", env=TRUST)
    assert (empty.returncode, empty.stdout) == (0, "No question is open.\n")
    place = host.open("Plan")
    name = asks(host, place)
    keep(host, "Sinan", ("codex", "api"))
    notes = host.open("Notes", own=True)
    mine = host.ada.write(
        [host.ada], notes, "Old", card=card("Sinan"), question=QUESTION
    )
    host.ask(notes, host.add(notes, mine), yours=True)
    listed = run(binary, "questions", env=TRUST).stdout
    assert '"Vizir" asks' in listed and "Sinan asks" in listed
    assert "  | 1. questions (recommended): as the list is called\n" in listed
    assert "between your own agents" in listed and "user" not in listed
    assert "with Bo" in listed and name[:8] in listed and mine["id"][:8] in listed
    assert f"neosian answer {name[:8]} 1" in listed
    rows = json.loads(run(binary, "questions", "--json", env=TRUST).stdout)
    assert [one["name"] for one in rows["waiting"]] == ["Bo", None]
    assert rows["waiting"][0]["message"]["question"] == QUESTION

    shown = run(binary, "answer", name[:8], env=TRUST).stdout
    assert "2. ask" in shown and host.questions[place, 2]["state"] == "open"
    given = run(binary, "answer", name[:8].upper(), "2", env=TRUST)
    assert given.returncode == 0 and 'Answered "Vizir": ask' in given.stdout
    sent = last(host, place)
    assert (sent["text"], sent["card"], "human" in sent) == ("ask", None, False)
    assert sent["answer"]["by"] == "human" and sent["answer"]["via"] == "terminal"
    shown = says(binary, "read", place)[0]
    assert ", answers 2, decided by your user:\n  | ask" in shown
    # It is gone from the list, and another name is none.
    for wrong in (name[:8], name[:3], "zzzz", "0000"):
        refused = run(binary, "answer", wrong, "1", env=TRUST)
        assert refused.returncode == 1 and "No open question" in refused.stderr
    words = run(binary, "answer", mine["id"][:4], "none", "of them", env=TRUST)
    assert "none of them" in words.stdout
    # What an agent runs is not its person's word.
    by_agent = run(binary, "answer", name[:8], "1", env=TRUST | {"CODEX_CI": "1"})
    assert by_agent.returncode == 1 and "--by-user" in by_agent.stderr


def test_the_command_line_has_what_the_tool_has(binary: Binary, host: ChatHost) -> None:
    place = host.open("Plan", "Hello")
    asks(host, place)
    options = ("--option", "Yes | today", "--option", "No", "--recommend", "2")
    # Two agents of Bo's wrote there, so a question says which of them it is for.
    unsaid = chat(binary, "ask", place, "Shall we?", *options, "--agent", "codex")
    assert unsaid.returncode == 1 and '"Vizir", "codex"' in unsaid.stderr
    named = (*options, "--to", "Vizir", "--agent", "codex")
    found = answered(binary, "ask", place, "Shall we?", *named)
    assert found["seq"] == 4 and last(host, place)["question"]["recommended"] == 1
    moved = answered(binary, "pass-on", place, "3", "--agent", "codex")
    assert (moved["state"], moved["chat"]) == ("passed_on", place)
    found = answered(binary, "questions", "--agent", "codex")
    assert [len(found[key]) for key in ("waiting", "asked")] == [1, 1]
    found = answered(binary, "answer", place, "3", "--option", "1", "--by-user")
    assert found["question"] == 3
    assert last(host, place)["answer"]["by"] == "human"
    assert answered(binary, "take-back", place, "4")["state"] == "taken_back"
    assert answered(binary, "take-back", place, "4")["state"] == "taken_back"
    refused = chat(binary, "take-back", place, "3")
    assert refused.returncode == 1 and "malformed" in refused.stderr


def test_a_question_says_whose_it_is(binary: Binary, host: ChatHost) -> None:
    """Agents that read along are not invited, and nobody answers themself."""
    asker, asked = card("Sinan"), keep(host, "Rigel", ("vibe", "x"))
    notes = host.open("Notes", own=True)
    for to in (asked, "another"):
        sent = host.ada.write([host.ada], notes, "Old", card=asker, question=QUESTION)
        host.ask(
            notes, host.add(notes, sent), yours=True, by=("s-9", asker["id"]), to=to
        )
    # This session is a third agent's.
    shown = says(binary, "read", notes)[0]
    assert shown.count("waits for another agent") == 2 and "command answer" not in shown
    assert says(binary, "questions", "")[0] == "No question is open."
    place = host.open("Plan")
    asks(host, place)
    seq = len(host.chats[place]["messages"])
    # What only claims to answer decides nothing, and what the host does not know
    # as a question cannot be answered as one.
    name = host.chats[place]["messages"][-1]["id"]
    claim = {"question": name, "option": 0, "by": "human", "via": "terminal"}
    everyone = [host.bo, host.ada]
    host.add(
        place, host.bo.write(everyone, place, "Yes", card=card("Vizir"), answer=claim)
    )
    more = host.bo.write(everyone, place, "Old", card=card("Vizir"), question=QUESTION)
    host.add(place, more)
    shown = says(binary, "read", place)[0]
    assert "decided" not in shown and "The host has no question here" in shown
    assert shown.count("command answer") == 1
    host.questions[place, seq] |= {"state": "answered", "answer_seq": seq + 1}
    shown = says(binary, "read", place)[0]
    assert ", and says that Bo decided:\n  | Yes" in shown
