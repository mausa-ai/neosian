"""What an agent looked at is kept with its conversation: beside the record, encrypted."""

from __future__ import annotations

import base64
import json
import re
import uuid
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

from tests.contract.chat_support import ChatHost, chat_host, signed_in
from tests.contract.profile_support import run
from tests.contract.support import Binary
from tests.contract.test_chat_pictures import PLACE, opened, png
from tests.contract.test_machine_login import SECRET, TRUST, record
from tests.contract.test_profile_capture import until

pytestmark = pytest.mark.contract


@pytest.fixture
def host(binary: Binary) -> Iterator[ChatHost]:
    with chat_host() as found:
        found.tool_fields = found.turn_records = True
        found.turns = {}
        signed_in(binary, found)
        yield found


def looks(binary: Binary, call: str, *files: bytes, **more: Any) -> Any:
    """The agent's step `call` gave it these pictures."""
    parts: list[dict[str, Any]] = [{"type": "text", "text": f"Shot {call}"}]
    for file in files:
        data = base64.b64encode(file).decode()
        source = {"type": "base64", "media_type": "image/png", "data": data}
        parts.append({"type": "image", "source": source})
    about = {"tool_name": "Read", "tool_input": {"file_path": "/else/a.png"}}
    event = {**about, "tool_use_id": call, "tool_response": parts, **more}
    result = record(binary, SECRET, "PostToolUse", **event)
    assert result.returncode == 0, (result.stdout, result.stderr)
    return json.loads(result.stdout)


def project_of(directory: Path) -> str:
    return "-".join(re.findall("[a-z0-9_]+", directory.name.lower()))


def land(binary: Binary) -> Any:
    home = str(binary.home)
    result = run(binary, "record-land", "--home", home, env=TRUST)
    return json.loads(result.stdout)


def ends(binary: Binary, **more: Any) -> Any:
    """The turn is over. What the hook started and this one send until nobody is at it."""
    assert record(binary, SECRET, "Stop", last_assistant_message="Seen", **more)
    until(lambda: not list(binary.home.glob("profile-spool/pending/*/*.jsonl")), "land")
    return sends(binary)


def sends(binary: Binary) -> Any:
    """What waited, once no other process of neosian sends."""
    return until(lambda: (it := land(binary))["slot"] == 1 and it, "a free slot")


def waiting(binary: Binary) -> list[bytes]:
    found = sorted((binary.home / "looked").rglob("0*"))
    return [one.read_bytes() for one in found]


def shown(host: ChatHost, page: str) -> list[Any]:
    _, *messages = host.chats[page]["messages"]
    return [host.ada.read(host.ada, one) for one in messages]


def spooled(binary: Binary) -> str:
    found = (binary.home / "profile-spool").glob("*.jsonl")
    return "".join(one.read_text("utf-8") for one in found)


def test_it_is_kept_with_the_step_and_not_in_the_record(
    binary: Binary, host: ChatHost
) -> None:
    record(binary, SECRET, "UserPromptSubmit", prompt="Look at the page")
    file = png(300, 200)
    looks(binary, "toolu_1", file, png(120, 90))
    looks(binary, "toolu_2", *[png(80 + n, 60) for n in range(5)])
    # The words of the step are in the record, with a word for each picture.
    text = spooled(binary)
    assert "Shot toolu_1" in text and "[picture, 300 x 200]" in text
    assert base64.b64encode(file).decode()[:40] not in text

    # Nothing goes before its turn is recorded.
    assert "pictures" not in land(binary)
    assert len(waiting(binary)) == 7 and not host.pictures and not host.pages
    ends(binary)
    until(lambda: not waiting(binary), "the pictures")
    [(session, page)] = host.pages.items()
    assert session.startswith("w-")
    said = shown(host, page)
    calls = [one["looked"]["call"] for one in said]
    assert calls == ["toolu_1", "toolu_2", "toolu_2"]
    assert [len(one["pictures"]) for one in said] == [2, 4, 1]
    assert said[0]["looked"]["at"] <= said[1]["looked"]["at"]
    first = said[0]["pictures"][0]
    assert (first["width"], first["height"]) == (300, 200)
    assert first["about"] == "Read · /else/a.png"
    data = opened(host, page, first)
    assert len(data) == first["bytes"] and PLACE not in data
    # Neither the key nor the words are the host's to read.
    asked = repr([call for call in host.calls if call[0].startswith("/chat/chats")])
    assert first["key"] not in asked and "a.png" not in asked
    # The agent stands under its folder, also when the client does not name it.
    [(name, row)] = host.cards.items()
    card = host.ada.open_own("agent card", name, row["card"])
    place = {"program": "codex", "project": project_of(binary.directory)}
    assert card["places"] == [place]

    # The next turn counts its steps anew, as some clients do. The host is told the turn
    # of each, so that it can erase them with it.
    record(binary, SECRET, "UserPromptSubmit", prompt="And now?")
    looks(binary, "toolu_1", png(90, 60))
    ends(binary)
    until(lambda: not waiting(binary), "the pictures")
    assert [one["looked"]["turn"] for one in shown(host, page)] == [1, 1, 1, 2]
    bodies = [body for path, _, _, body in host.calls if path.endswith("/messages")]
    assert [body["turn"] for body in bodies] == [1, 1, 1, 2]
    assert all(body["session"] == session for body in bodies)


def test_nothing_leaves_of_a_turn_that_is_never_recorded(
    binary: Binary, host: ChatHost
) -> None:
    record(binary, SECRET, "UserPromptSubmit", prompt="Look at the page")
    looks(binary, "toolu_1", png(300, 200))
    [folder] = (binary.home / "looked").glob("w-*")
    # Another session of this computer ends its turn and sends what it has.
    other = {"session_id": "another"}
    record(binary, SECRET, "UserPromptSubmit", prompt="Me too", **other)
    looks(binary, "toolu_9", png(100, 90), **other)
    ends(binary, **other)
    until(lambda: len(waiting(binary)) == 1, "the other's picture")
    assert folder.name not in host.pages and len(host.pages) == 1
    # The person sees something on the screen that nobody should keep.
    assert run(binary, "record", "pause", folder.name, env=TRUST).returncode == 0
    assert not waiting(binary)
    sends(binary)
    assert folder.name not in host.pages and len(host.pictures) == 1


def test_a_turn_that_is_held_keeps_its_pictures_here(
    binary: Binary, host: ChatHost
) -> None:
    record(binary, SECRET, "UserPromptSubmit", prompt="Look at the page")
    looks(binary, "toolu_1", png(300, 200))
    host.refuse = [("turn", 400, "value_error")] * 2
    ends(binary)
    # The turn after it goes, with its own.
    record(binary, SECRET, "UserPromptSubmit", prompt="And now?")
    looks(binary, "toolu_1", png(90, 60))
    host.refuse = []
    ends(binary)
    until(lambda: len(waiting(binary)) == 1, "the picture of the second turn")
    [page] = host.pages.values()
    [only] = shown(host, page)
    assert only["pictures"][0]["width"] == 90 and only["looked"]["turn"] == 1
    # Whoever drops the turn drops what belongs to it.
    dropped = run(binary, "record", "held", "--discard", "--all", env=TRUST)
    assert dropped.returncode == 0, (dropped.stdout, dropped.stderr)
    assert not waiting(binary)


def test_one_that_is_refused_keeps_no_other_waiting(
    binary: Binary, host: ChatHost
) -> None:
    host.refuse = [("/chat/chats", 422, "validation_failed")] * 2
    other = {"session_id": "another"}
    for session in ({}, other):
        record(binary, SECRET, "UserPromptSubmit", prompt="Look", **session)
        # A long command is a long name, and still one line in the file.
        event = {"tool_input": {"command": "shot " * 20_000}, **session}
        looks(binary, "toolu_1", png(300, 200), **event)
        ends(binary, **session)
    sends(binary)
    until(lambda: not waiting(binary) or not sends(binary), "both pictures")
    assert len(host.pages) == 2
    for page in host.pages.values():
        [one] = shown(host, page)
        assert len(one["pictures"][0]["about"]) <= 300


def test_new_keys_lose_no_picture(binary: Binary, host: ChatHost) -> None:
    record(binary, SECRET, "UserPromptSubmit", prompt="Look at the page")
    looks(binary, "toolu_1", png(300, 200))
    ends(binary)
    until(lambda: not waiting(binary), "the first picture")
    [page] = host.pages.values()
    # It asks for the new ones and tries again at once, and then with the next turn.
    changed = (f"/chat/chats/{page}/messages", 409, "chat_keys_changed")
    host.refuse = [changed] * 100
    record(binary, SECRET, "UserPromptSubmit", prompt="And now?")
    looks(binary, "toolu_2", png(200, 300))
    ends(binary)
    assert len(waiting(binary)) == 1
    host.refuse = []
    sends(binary)
    assert not waiting(binary) and len(host.chats[page]["messages"]) == 3


def test_a_lost_answer_keeps_it_once(binary: Binary, host: ChatHost) -> None:
    record(binary, SECRET, "UserPromptSubmit", prompt="Look at the page")
    looks(binary, "toolu_1", png(300, 200))
    host.lose = ["/chat/chats"] * 100
    ends(binary)
    assert len(waiting(binary)) == 1
    host.lose = []
    sends(binary)
    [page] = host.pages.values()
    assert not waiting(binary)
    assert len(host.chats[page]["messages"]) == 2


def test_it_waits_while_the_host_is_away_and_goes_with_a_pause(
    binary: Binary, host: ChatHost
) -> None:
    record(binary, SECRET, "UserPromptSubmit", prompt="Look at the page")
    looks(binary, "toolu_1", png(300, 200))
    host.refuse = [("/chat/", 503, "unavailable")] * 100
    ends(binary)
    assert len(waiting(binary)) == 1
    host.refuse = []
    # The person wants nothing kept of this conversation any more.
    [folder] = (binary.home / "looked").glob("w-*")
    assert run(binary, "record", "pause", folder.name, env=TRUST).returncode == 0
    assert not waiting(binary)
    looks(binary, "toolu_2", png(300, 200))
    assert not waiting(binary)
    sends(binary)
    assert not host.pictures


def test_with_memory_off_nothing_is_kept(binary: Binary, host: ChatHost) -> None:
    record(binary, SECRET, "UserPromptSubmit", prompt="Look at the page")
    looks(binary, "toolu_1", png(300, 200))
    off = run(binary, "login", "--refresh", "--capture", "off", env=TRUST)
    assert off.returncode == 0, off.stderr
    looks(binary, "toolu_2", png(300, 200))
    land(binary)
    # What waited stays until it is on again, as the turns do.
    assert len(waiting(binary)) == 1 and not host.pictures
    assert run(binary, "logout", env=TRUST).returncode == 0
    assert not waiting(binary)


def test_what_is_not_recorded_is_not_kept_either(
    binary: Binary, host: ChatHost
) -> None:
    record(binary, SECRET, "UserPromptSubmit", prompt="Look at the page")
    looks(binary, "toolu_1", png(300, 200), agent_id="helper")
    looks(binary, "toolu_2", b"<svg onload='alert(1)'/>" * 200)
    assert not waiting(binary)
    ends(binary)
    assert not host.pictures


def test_the_policy_holds_for_pictures_too(binary: Binary, host: ChatHost) -> None:
    record(binary, SECRET, "UserPromptSubmit", prompt="Look at the page")
    looks(binary, "toolu_1", png(300, 200))
    [first] = (binary.home / "looked").rglob("0*")
    # Another policy closes the turn. What comes after it belongs to the next one.
    host.policy = {
        "fields": ["prompt", "assistant", "tool_outputs"],
        "remove_keys": ["secret"],
        "replacements": [{"from": "take", "to": "[x]"}],
    }
    host.etag = '"2"'
    again = run(binary, "login", "--refresh", env=TRUST)
    assert again.returncode == 0, again.stderr
    data = base64.b64encode(png(120, 90)).decode()
    answer = {"secret": data, "image": base64.b64encode(png(90, 60)).decode()}
    tool = "mcp__browser__take_shot"
    looks(binary, "toolu_2", tool_response=answer, tool_name=tool)
    # Neither what the tool was asked, nor what the policy removes or replaces.
    text = b"".join(waiting(binary)).split(b"\n")
    assert len(waiting(binary)) == 2 and not first.exists()
    assert "[picture, 90 x 60]" in spooled(binary) and data[:40] not in spooled(binary)
    heads = [json.loads(line) for line in text if line.startswith(b"{")]
    assert "[x]_shot" in [head["title"] for head in heads]
    ends(binary)
    [page] = host.pages.values()
    of = {one["looked"]["call"]: one for one in shown(host, page)}
    [picture] = of["toolu_2"]["pictures"]
    assert (picture["width"], picture["about"]) == (90, "[x]_shot")


def test_a_picture_that_the_person_gave_is_kept_with_its_turn(
    binary: Binary, host: ChatHost
) -> None:
    def given(name: str, data: bytes) -> Path:
        file = binary.home / "given" / str(uuid.uuid4()) / name
        file.parent.mkdir(parents=True)
        file.write_bytes(data)
        return file

    line = "Files from the person, on this computer:"
    before, after = given("before.png", png(80, 60)), given("after.png", png(120, 90))
    table, other = given("t.csv", b"a,b"), binary.directory / "mine.png"
    other.write_bytes(png(30, 30))
    record(binary, SECRET, "UserPromptSubmit", prompt=f"{line}\n{before}")
    ends(binary)
    words = f"Look\n\n{line}\n{after}\n{table}\n{other}"
    record(binary, SECRET, "UserPromptSubmit", prompt=words)
    looks(binary, "toolu_1", png(50, 50))
    ends(binary)
    until(lambda: not waiting(binary), "the pictures")
    [page] = host.pages.values()
    said = [one for one in shown(host, page) if one["looked"].get("given")]
    found = [(one["looked"]["turn"], one["pictures"][0]["about"]) for one in said]
    assert sorted(found) == [(1, "before.png"), (2, "after.png")]
    assert all("call" not in one["looked"] for one in said)
    assert "given" not in shown(host, page)[-1]["looked"]
