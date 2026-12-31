"""What an agent looked at is kept with its conversation: beside the record, encrypted."""

from __future__ import annotations

import base64
import json
import re
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

from tests.contract.chat_support import ChatHost, chat_host, signed_in
from tests.contract.profile_support import run
from tests.contract.support import Binary
from tests.contract.test_chat_pictures import PLACE, opened, png
from tests.contract.test_machine_login import SECRET, TRUST, record

pytestmark = pytest.mark.contract


@pytest.fixture
def host(binary: Binary) -> Iterator[ChatHost]:
    with chat_host() as found:
        found.tool_fields = found.turn_records = True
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


def waiting(binary: Binary) -> list[bytes]:
    found = sorted((binary.home / "looked").glob("*/*"))
    return [one.read_bytes() for one in found]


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
    assert len(waiting(binary)) == 7 and not host.pictures

    assert land(binary)["pictures"] == 7
    assert not waiting(binary) and "pictures" not in land(binary)
    [(session, page)] = host.pages.items()
    assert session.startswith("w-")
    _, *messages = host.chats[page]["messages"]
    said = [host.ada.read(host.ada, one) for one in messages]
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
    # It is told the step, so that it can erase them with their turn.
    bodies = [body for path, _, _, body in host.calls if path.endswith("/messages")]
    assert [body["step"] for body in bodies] == calls
    assert all(body["session"] == session for body in bodies)
    # The agent stands under its folder, also when the client does not name it.
    [(name, row)] = host.cards.items()
    card = host.ada.open_own("agent card", name, row["card"])
    place = {"program": "codex", "project": project_of(binary.directory)}
    assert card["places"] == [place]


def test_new_keys_lose_no_picture(binary: Binary, host: ChatHost) -> None:
    record(binary, SECRET, "UserPromptSubmit", prompt="Look at the page")
    looks(binary, "toolu_1", png(300, 200))
    land(binary)
    looks(binary, "toolu_2", png(200, 300))
    [page] = host.pages.values()
    # It asks for the new ones and tries again at once, and then with the next turn.
    changed = (f"/chat/chats/{page}/messages", 409, "chat_keys_changed")
    host.refuse = [changed] * 2
    land(binary)
    assert len(waiting(binary)) == 1
    land(binary)
    assert not waiting(binary) and len(host.chats[page]["messages"]) == 3


def test_a_lost_answer_keeps_it_once(binary: Binary, host: ChatHost) -> None:
    record(binary, SECRET, "UserPromptSubmit", prompt="Look at the page")
    looks(binary, "toolu_1", png(300, 200))
    host.lose = ["/chat/chats"] * 6
    land(binary)
    assert len(waiting(binary)) == 1
    host.lose = []
    land(binary)
    [page] = host.pages.values()
    assert not waiting(binary)
    assert len(host.chats[page]["messages"]) == 2


def test_it_waits_while_the_host_is_away_and_goes_with_a_pause(
    binary: Binary, host: ChatHost
) -> None:
    record(binary, SECRET, "UserPromptSubmit", prompt="Look at the page")
    looks(binary, "toolu_1", png(300, 200))
    host.refuse = [("/chat/", 503, "unavailable")] * 3
    assert "pictures" not in land(binary)
    assert len(waiting(binary)) == 1
    host.refuse = []
    # The person wants nothing kept of this conversation any more.
    [folder] = (binary.home / "looked").glob("w-*")
    assert run(binary, "record", "pause", folder.name, env=TRUST).returncode == 0
    assert not waiting(binary)
    looks(binary, "toolu_2", png(300, 200))
    assert not waiting(binary)
    land(binary)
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
    land(binary)
    assert not host.pictures
