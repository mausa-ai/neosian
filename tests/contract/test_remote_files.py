"""Files that a person gives an open session: fetched, checked and written here."""

from __future__ import annotations

import json
import os
import uuid
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

from tests.contract.chat_crypto import b64, unb64
from tests.contract.harness_support import eventually
from tests.contract.profile_support import run
from tests.contract.remote_support import (
    PIECE,
    RemoteHost,
    Session,
    attached,
    is_private,
    remote_host,
    signed_in,
)
from tests.contract.support import Binary
from tests.contract.test_chat_pictures import png
from tests.contract.test_machine_login import TRUST
from tests.contract.test_remote import turn

pytestmark = pytest.mark.contract
LINE = "Files from the person, on this computer:"


@pytest.fixture
def host(binary: Binary) -> Iterator[RemoteHost]:
    with remote_host() as found:
        assert signed_in(binary, found)["remote"]["on"] is True
        yield found


def sends(session: Session, text: str, *files: dict[str, Any]) -> str:
    """The person sends a prompt: its ID."""
    name = str(uuid.uuid4())
    body = json.dumps({"text": text, "files": list(files)})
    session.page(**session.command("prompt", body, name=name))
    return name


def orders(session: Session) -> dict[str, Any]:
    """What the plugin is asked to do next, past what it is only told."""
    while "do" not in (found := session.line()):
        pass
    return found


def given(binary: Binary) -> list[Path]:
    return [one for one in (binary.home / "given").rglob("*") if one.is_file()]


def said(session: Session, kind: str) -> dict[str, Any]:
    """The next event of this kind that a page reads."""
    after = 0
    while True:
        found = session.read(session.run, after)
        for event in map(json.loads, found["events"]):
            after += 1
            if event["kind"] == kind:
                return dict(event)


def test_the_agent_gets_the_files_and_the_host_has_them_no_more(
    binary: Binary, host: RemoteHost
) -> None:
    picture, table = png(300, 200), os.urandom(2 * PIECE + 5)
    with attached(binary, host) as session:
        # The page offers files only to a session that takes them.
        assert json.loads(session.ready()["about"])["files"] is True
        files = host.takes("sign-in page.png", picture), host.takes("t.csv", table)
        assert len(host.files) == 4 and picture not in host.files.values()
        name = sends(session, "Look at these", *files)
        told = session.line()
        folder = binary.home / "given" / name
        paths = [str(folder / "sign-in page.png"), str(folder / "t.csv")]
        text = "\n".join(["Look at these", "", LINE, *paths])
        assert told == {
            "do": "prompt",
            "id": name,
            "text": text,
            "files": paths,
            "pictures": paths[:1],
        }
        assert [Path(one).read_bytes() for one in paths] == [picture, table]
        assert all(is_private(Path(one)) for one in paths)
        # The agent need not wait for that.
        assert eventually(lambda: host.files == {})

        # The plugin says what it gave the agent. A page reads the person's words.
        session.does(
            {"kind": "said", "id": name, "text": text, "from": "remote", "later": False}
        )
        event = said(session, "said")
        assert event["text"] == "Look at these"
        shown, other = event["files"]
        assert (shown["name"], shown["bytes"]) == ("sign-in page.png", len(picture))
        assert (shown["picture"]["width"], shown["picture"]["height"]) == (300, 200)
        assert other == {"name": "t.csv", "bytes": len(table)}
        assert unb64(session.sees(shown["picture"]["id"]))[:4] == b"\x89PNG"
        assert str(binary.home) not in json.dumps(event)


def test_prompts_stay_in_their_order_and_need_no_words(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        session.ready()
        host.hands_out.clear()
        first = sends(session, "", host.takes("a.txt", b"a"))
        second = sends(session, "After it")
        # The session goes on meanwhile, and what it does is on the page.
        session.does({"kind": "text", "step": "1", "add": "Working"})
        assert said(session, "text")["add"] == "Working"
        host.hands_out.set()
        told = orders(session)
        assert told["id"] == first and told["text"].startswith(LINE)
        session.does({"kind": "start", "begun": first}, {"kind": "end"})
        after = {"do": "prompt", "id": second, "text": "After it"}
        assert orders(session) == after


def test_what_is_not_what_the_person_gave_is_written_nowhere(
    binary: Binary, host: RemoteHost
) -> None:
    def file(**other: Any) -> dict[str, Any]:
        return host.takes("a.txt", b"what they gave" * 90_000, **other)

    def another_in_its_place() -> dict[str, Any]:
        one, two = file(), file()
        host.files[one["pieces"][0]] = host.files[two["pieces"][0]]
        return one

    def lost() -> dict[str, Any]:
        one = file()
        del host.files[one["pieces"][1]]
        return one

    def turned() -> dict[str, Any]:
        one = file()
        return {**one, "pieces": one["pieces"][::-1]}

    zero = b64(bytes(32))
    large = {"bytes": 33 * PIECE, "pieces": [str(uuid.uuid4())] * 33}
    bad = [
        another_in_its_place(),
        lost(),
        turned(),
        file(account=str(uuid.uuid4())),
        file(told={"sha256": zero}),
        file(told={"key": zero}),
        file(told={"bytes": 90_000}),
        file(told={"pieces": ["../machine", "../machine"]}),
        file(told=large),
    ]
    with attached(binary, host) as session:
        session.ready()
        names = [sends(session, "Look", one) for one in bad]
        # With one that is good, all of it is refused.
        names.append(sends(session, "Look", host.takes("b.txt", b"b"), bad[1]))
        names.append(sends(session, "Look", *[host.takes("c", b"c")] * 11))
        last = sends(session, "Go on", file())
        assert orders(session)["id"] == last
        events: list[dict[str, Any]] = []
        while len(events) < len(names):
            found = session.read(session.run, len(events))
            events += map(json.loads, found["events"])
        assert {one["kind"] for one in events} == {"refused"}
        assert {one["why"] for one in events} == {"files"}
        assert sorted(one["id"] for one in events) == sorted(names)
        # The same file without any of that is there, and nothing else.
        [one] = given(binary)
        assert one == binary.home / "given" / last / "a.txt"
        assert one.read_bytes() == b"what they gave" * 90_000


def test_a_name_is_no_way_out_of_its_folder(binary: Binary, host: RemoteHost) -> None:
    names = ["../../config.toml", "/etc/hosts", ".zshrc", "", "a.txt", "A.txt"]
    with attached(binary, host) as session:
        session.ready()
        files = [host.takes(one, b"x") for one in names]
        name = sends(session, "Look", *files)
        told = session.line()
    folder = binary.home / "given" / name
    assert [Path(one).parent for one in told["files"]] == [folder] * len(names)
    found = [Path(one).name for one in told["files"]]
    # Where capitals do not count, as on a Mac, the last two would be one file.
    last = "A-2.txt" if (folder / "CONFIG.TOML").exists() else "A.txt"
    assert found == ["config.toml", "hosts", "zshrc", "file", "a.txt", last]
    assert sorted(given(binary)) == sorted(folder / one for one in found)


def test_they_go_when_the_person_signs_out_or_turns_it_off(
    binary: Binary, host: RemoteHost
) -> None:
    with attached(binary, host) as session:
        session.ready()
        sends(session, "Look", host.takes("a.txt", b"a"))
        session.line()
        assert len(given(binary)) == 1
        # A prompt whose files still come does not arrive once it is off.
        host.hands_out.clear()
        file = host.takes("b.txt", b"b")
        late = sends(session, "Too late", file)
        assert eventually(lambda: file["pieces"][0] in str(host.seen))
        turn(binary, False)
        found = session.line()
        while found.get("event") != "off":
            assert found.get("do") is None
            found = session.line()
        assert session.stands()["on"] is False
        turn(binary, True)
        session.ready()
        # The page hears that it goes nowhere, and what still came does not stay.
        refused = said(session, "refused")
        assert (refused["id"], refused["why"]) == (late, "over")
        host.hands_out.set()
        last = sends(session, "Now")
        assert orders(session)["id"] == last
        assert eventually(lambda: not (binary.home / "given" / late).exists())
    assert run(binary, "logout", env=TRUST).returncode == 0
    assert not (binary.home / "given").exists()
