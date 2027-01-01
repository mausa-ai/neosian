"""Choices: what an agent puts to its own person, and goes on meanwhile."""

from __future__ import annotations

from collections.abc import Iterator
from datetime import UTC, datetime
from typing import Any
from urllib.parse import parse_qs

import pytest

from tests.contract.chat_support import AT, ChatHost, answered, chat_host, signed_in
from tests.contract.support import Binary
from tests.contract.test_chat import tool
from tests.contract.test_chat_pictures import hook, png
from tests.contract.test_chat_turns import later, said
from tests.contract.test_chat_wait import notice, waiting

pytestmark = pytest.mark.contract
SESSION = "w-one"
CHOICE: dict[str, Any] = {
    "command": "choice",
    "session": SESSION,
    "text": "Which colours?",
    "options": ["Calm | greys and one blue", "Warm"],
    "recommended": 1,
}


@pytest.fixture
def host(binary: Binary) -> Iterator[ChatHost]:
    with chat_host() as found:
        signed_in(binary, found)
        yield found


def now() -> str:
    """An answer older than its question would be one that is served again."""
    return datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%S.%fZ")


def puts(binary: Binary, host: ChatHost, **more: Any) -> tuple[str, str, int]:
    """What the agent is told, and where its choice is."""
    [(text, failed)] = tool(binary, CHOICE | more)[1]
    assert not failed, text
    place = host.pages[more.get("session", SESSION)]
    return text, place, len(host.chats[place]["messages"])


def chooses(
    host: ChatHost,
    place: str,
    question: int,
    option: int | None,
    text: str,
    *,
    signed_in: bool = True,
) -> int:
    """The person taps an option on the card, or writes something else."""
    asked = host.chats[place]["messages"][question - 1]["id"]
    answer = {"question": asked, "option": option, "by": "human", "via": "browser"}
    about = {"human": True, "reply_to": asked, "answer": answer, "sent_at": now()}
    seq = host.add(place, host.ada.write([host.ada], place, text, **about))
    if signed_in:
        host.by_person.setdefault(place, set()).add(seq)
    host.questions[place, question] |= {
        "state": "answered",
        "answer_seq": seq,
        "closed_at": AT,
    }
    host.chats[place]["unread"] = 1
    return seq


def test_an_agent_puts_a_choice_and_goes_on(binary: Binary, host: ChatHost) -> None:
    for name in ("calm.png", "warm.png"):
        (binary.directory / name).write_bytes(png())
    pictures = ["calm.png | The calm one", "warm.png | The warm one"]
    text, place, seq = puts(binary, host, pictures=pictures)
    assert f"question {seq} in chat {place}" in text
    assert 'Go on with "Calm" and do not wait' in text and "by_user" in text
    found = host.ada.read(host.ada, host.chats[place]["messages"][-1])
    assert found["question"] == {
        "text": "Which colours?",
        "options": [
            {"label": "Calm", "note": "greys and one blue"},
            {"label": "Warm", "note": None},
        ],
        "recommended": 0,
        "go_on": True,
    }
    assert [one["about"] for one in found["pictures"]] == [
        "The calm one",
        "The warm one",
    ]
    # A web app that knows no choices shows it as text.
    assert found["text"].endswith('I go on with "Calm" until you say otherwise.')
    [body] = [body for path, _, _, body in host.calls if path.endswith("/messages")]
    assert body["question"] is True and len(body["pictures"]) == 2
    assert body["session"] == SESSION and not body.get("wake") and not body.get("to")
    asked = repr([call for call in host.calls if call[0].startswith("/chat/chats")])
    assert "Which colours" not in asked and "Warm" not in asked
    # Without an option of its own, or when it says so, it waits with that part.
    for more in ({"recommended": None}, {"go_on": False}):
        text, _, seq = puts(binary, host, **more)
        assert "Leave this part open" in text and "Go on with" not in text
        found = host.ada.read(host.ada, host.chats[place]["messages"][-1])
        assert found["question"]["go_on"] is False
        assert found["text"].endswith("I wait with this part.")
    assert len(host.pages) == 1


def test_a_choice_that_cannot_be_one_is_not_sent(
    binary: Binary, host: ChatHost
) -> None:
    (binary.directory / "calm.png").write_bytes(png())
    wrong: list[tuple[dict[str, Any], str]] = [
        ({"recommended": None, "go_on": True}, "name it with recommended"),
        ({"recommended": 3}, "1 to 2"),
        ({"options": ["Only"]}, "two to four options"),
        ({"pictures": ["calm.png | The calm one"]}, "one for each option"),
        ({"session": None}, "needs session"),
        ({"text": None}, "needs text"),
    ]
    _, said_ = tool(binary, *(CHOICE | change for change, _ in wrong))
    for (text, failed), (change, why) in zip(said_, wrong, strict=True):
        assert failed and why in text, (change, text)
    assert not any(path.endswith("/messages") for path, *_ in host.calls)
    # Only from a turn of the session it names, as with a picture.
    one = hook(binary, "UserPromptSubmit", "one", prompt="Make it nicer")
    assert not tool(binary, CHOICE | {"session": one})[1][0][1]
    hook(binary, "Stop", "one")
    [(text, failed)] = tool(binary, CHOICE | {"session": one})[1]
    assert failed and "no turn runs in it" in text


def test_the_session_hears_what_its_person_chose(
    binary: Binary, host: ChatHost
) -> None:
    with waiting(binary, "--session", "native-1") as wait:
        # The name its context banner gives it, as the agent gives it to the tool.
        session = host.said.get(timeout=10)["session"]
        _, place, question = puts(binary, host, session=session)
        host.tell.put({"type": "ready"})
        assert wait.line()["event"] == "ready"
        # Nobody has to hear what was not said in a browser of theirs.
        false = chooses(host, place, question, 1, "Warm", signed_in=False)
        notice(host, place, false)
        seq = chooses(host, place, question, 1, "Warm")
        notice(host, place, seq)
        told = wait.line()
        assert (told["seq"], told["wake"]) == (seq, True)
        heard = f'Your user chose "Warm" for the choice you put to them, question {question}'
        assert heard in told["notice"] and told["choice"] == told["notice"]
        # There is nothing left to read.
        assert host.reads[-1][:2] == (place, seq)
        # They change their mind, and only the last answer is told.
        before = chooses(host, place, question, 0, "Calm")
        last = chooses(host, place, question, None, "Neither: use green")
        notice(host, place, before)
        notice(host, place, last)
        told = wait.line()
        assert told["seq"] == last and "in their own words" in told["notice"]
        assert f"after {last - 1}, session {session}" in told["notice"]
        assert "green" not in told["notice"]
        assert host.reads[-1][:2] == (place, seq)


@pytest.mark.parametrize("agent", ["agy", "cursor", "muse-code", "vibe"])
def test_a_client_that_nothing_wakes_hears_it_at_its_next_step(
    binary: Binary, host: ChatHost, agent: str
) -> None:
    assert "neosian chat]" not in said(binary, agent, "tool")[0]
    looks = [host.looks.get() for _ in range(host.looks.qsize())]
    session = parse_qs(looks[-1])["session"][0]
    later(binary)
    _, place, question = puts(binary, host, session=session)
    assert "neosian chat]" not in said(binary, agent, "tool")[0]
    chooses(host, place, question, 1, "Warm")
    later(binary)
    text, screen = said(binary, agent, "tool")
    assert text.count("[neosian chat]") == 1 and 'chose "Warm"' in text
    shows = agent in ("muse-code", "vibe")
    assert screen == ("neosian: your agent hears what you chose." if shows else "")
    later(binary)
    assert "neosian chat]" not in said(binary, agent, "tool")[0]
    host.open("Plan", "Hello", unread=1)
    chooses(host, place, question, None, "Green")
    later(binary)
    text = said(binary, agent, "tool")[0]
    assert "in their own words" in text and "Messages you have not read" in text


def test_an_agent_passes_on_what_it_was_told_in_the_terminal(
    binary: Binary, host: ChatHost
) -> None:
    args = ("Which colours?", "--option", "Calm", "--option", "Warm")
    put = answered(binary, "choice", *args, "--recommend", "2", "--session", SESSION)
    place, question = put["chat"], put["question"]
    assert place == host.pages[SESSION]
    answer = {"command": "answer", "chat": place, "question": question, "option": 1}
    answer |= {"session": SESSION}
    [(text, failed)] = tool(binary, answer)[1]
    assert failed and "Only your user answers this choice" in text
    [(text, failed)] = tool(binary, answer | {"by_user": True})[1]
    assert not failed, text
    found = host.ada.read(host.ada, host.chats[place]["messages"][-1])
    assert (found["text"], found["answer"]["by"]) == ("Calm", "human")
    assert host.questions[place, question]["state"] == "answered"
    assert host.chats[place]["wake"] is None
