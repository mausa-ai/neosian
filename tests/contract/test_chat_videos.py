"""A video: an agent shows one to its own person, and sends none to anybody."""

from __future__ import annotations

import struct
from collections.abc import Iterator
from typing import Any

import pytest
from cryptography.hazmat.primitives.ciphers.aead import AESGCM

from tests.contract.chat_crypto import labelled, unb64
from tests.contract.chat_support import ChatHost, answered, chat, chat_host, signed_in
from tests.contract.support import Binary
from tests.contract.test_chat import tool
from tests.contract.test_chat_pictures import png

pytestmark = pytest.mark.contract
SESSION = "w-one"
PIECE = 1024 * 1024


@pytest.fixture
def host(binary: Binary) -> Iterator[ChatHost]:
    with chat_host() as found:
        signed_in(binary, found)
        yield found


def atom(name: bytes, *inside: bytes) -> bytes:
    body = b"".join(inside)
    return struct.pack("!I", len(body) + 8) + name + body


def mp4(filling: int = 100, codec: bytes = b"avc1", profile: int = 100) -> bytes:
    """What neosian reads of one, with the index behind the frames."""
    sample = bytes(24) + struct.pack("!HH", 640, 360) + bytes(50)
    sample += atom(b"avcC", bytes([1, profile, 0, 31]))
    stored = atom(b"stsd", bytes(4), struct.pack("!I", 1), atom(codec, sample))
    media = atom(b"hdlr", bytes(8), b"vide", bytes(12))
    media += atom(b"minf", atom(b"stbl", stored))
    clock = bytes(12) + struct.pack("!II", 1000, 12_500) + bytes(80)
    track = atom(b"trak", atom(b"tkhd", bytes(84)), atom(b"mdia", media))
    index = atom(b"moov", atom(b"mvhd", clock), track)
    frames = atom(b"mdat", bytes(range(256)) * (filling // 256 + 1))
    return atom(b"ftyp", b"isom", bytes(4), b"isomavc1") + frames + index


def opened(host: ChatHost, place: str, video: dict[str, Any]) -> bytes:
    """As the browser does it: piece by piece, each with its number."""
    key = AESGCM(unb64(video["key"]))
    whole = b""
    for number, one in enumerate(video["pieces"]):
        sealed = host.pictures[place, one]
        assert len(sealed) <= PIECE + 16
        aad = labelled("video", place, one)
        whole += key.decrypt(number.to_bytes(12, "big"), sealed, aad)
    return whole


def test_what_an_agent_recorded_only_its_person_can_play(
    binary: Binary, host: ChatHost
) -> None:
    data = mp4(2 * PIECE + 500)
    # By what it is, whatever its name says.
    (binary.directory / "walk.bin").write_bytes(data)
    show = {"command": "show", "session": SESSION, "text": "The new start."}
    _, said = tool(binary, show | {"pictures": ["walk.bin | The page opens"]})
    assert not said[0][1], said
    assert "a video of 640 x 360 pixels" in said[0][0]
    [page] = host.pages.values()
    _, message = host.chats[page]["messages"]
    assert [key["account"] for key in message["keys"]] == [host.ada.account]
    found = host.ada.read(host.ada, message)
    video = found["video"]
    assert (found["text"], video["about"]) == ("The new start.", "The page opens")
    assert "pictures" not in found
    assert (video["type"], video["bytes"]) == ("video/mp4", len(data))
    assert (video["width"], video["height"], video["seconds"]) == (640, 360, 12)
    # The first frame needs the beginning and the index at the end.
    assert (len(video["pieces"]), video["first"]) == (3, [0, 2])
    assert opened(host, page, video) == data
    # The host has neither the key nor the words, and hears nothing of a video.
    asked = repr([call for call in host.calls if call[0].startswith("/chat/chats")])
    for secret in (video["key"], "page opens", "video/mp4"):
        assert secret not in asked
    [named] = [body for path, _, _, body in host.calls if path.endswith("/messages")]
    assert named["pictures"] == video["pieces"] and not named.get("wake")


def test_a_lost_answer_shows_a_video_once(binary: Binary, host: ChatHost) -> None:
    (binary.directory / "walk.mp4").write_bytes(mp4())
    host.lose = ["/chat/chats"] * 2
    args = ("--session", SESSION, "--video", "walk.mp4", "--about", "The page")
    [shown] = answered(binary, "show", *args)["shown"]
    assert shown == {
        **{"type": "video/mp4", "bytes": len(mp4()), "width": 640, "height": 360},
        **{"seconds": 12, "about": "The page"},
    }
    assert len(host.pages) == len(host.pictures) == 1


def test_a_video_goes_to_nobody_else_and_only_when_it_plays(
    binary: Binary, host: ChatHost
) -> None:
    files = {
        "good.mp4": mp4(),
        "new.mp4": mp4(codec=b"hvc1"),
        "My page 2.mp4": mp4(profile=244),
        "open.mp4": mp4()[:200],
        "long.mp4": mp4(32 * PIECE),
        "shot.png": png(),
    }
    for name, data in files.items():
        (binary.directory / name).write_bytes(data)
    show: dict[str, Any] = {"command": "show", "session": SESSION}
    calls: list[tuple[list[str], str]] = [
        (["new.mp4"], "does not play in every browser"),
        (["My page 2.mp4"], "ffmpeg -i 'My page 2.mp4' -c:v libx264 -pix_fmt yuv420p"),
        (["open.mp4"], "not finished"),
        (["long.mp4"], "larger than 32 MiB"),
        (["good.mp4", "shot.png"], "one video at a time"),
    ]
    requests = [
        show | {"pictures": [f"{name} | What it shows" for name in names]}
        for names, _ in calls
    ]
    send = {"command": "send", "text": "see", "answer_needed": False}
    send |= {"pictures": ["good.mp4 | The page"]}
    _, said = tool(binary, *requests)
    for (_, why), (text, failed) in zip(calls, said, strict=True):
        assert failed and why in text, text
    assert host.pages == {} and host.pictures == {}
    # Not even to one's own agents: a chat is not the page of a session.
    own = host.open("Mine", "Hello", own=True)
    _, [(text, failed)] = tool(binary, send | {"chat": own})
    assert failed and "only with show" in text
    done = chat(binary, "send", own, "see", "--video", "good.mp4", "--about", "x")
    assert done.returncode != 0 and host.pictures == {}
