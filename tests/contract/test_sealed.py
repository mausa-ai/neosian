"""Memory and history with full encryption, on real files and against a host that keeps
what it cannot read."""

from __future__ import annotations

import json
import os
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

from tests.contract.chat_support import signed_in
from tests.contract.profile_support import run
from tests.contract.sealed_support import PROJECT, SealedHost, sealed_host
from tests.contract.support import Binary
from tests.contract.test_machine_login import TRUST
from tests.contract.test_profile_capture import until

pytestmark = pytest.mark.contract


@pytest.fixture
def host() -> Iterator[SealedHost]:
    with sealed_host() as found:
        yield found


@pytest.fixture
def desk(binary: Binary, tmp_path: Path) -> Binary:
    """Another computer of the same person."""
    directory = tmp_path / "desk"
    directory.mkdir()
    return Binary(binary.executable, directory)


def memory(binary: Binary, *args: str) -> Any:
    return run(binary, "memory", *args, env=TRUST)


def wrote(binary: Binary, path: str, text: str) -> None:
    done = memory(binary, "create", path, "--content", text)
    assert done.returncode == 0, done.stderr


def shown(binary: Binary, path: str) -> str:
    done = memory(binary, "view", path)
    assert done.returncode == 0, done.stderr
    text: str = done.stdout
    return text


def later(binary: Binary) -> None:
    """As if this computer had last asked the host some minutes ago."""
    for file in Path(binary.environment()["NEOSIAN_HOME"], "sealed").rglob("*.asked"):
        file.unlink()


def hook(binary: Binary, event: str, **more: Any) -> Any:
    payload = {"session_id": "native-1", "cwd": str(binary.directory)}
    payload |= {"hook_event_name": event, **more}
    command = ("record", "--agent", "claude-code")
    done = run(binary, *command, env=TRUST, stdin=json.dumps(payload))
    assert done.returncode == 0, done.stderr
    return done


def sends(binary: Binary) -> Any:
    """Once no other process of neosian sends either."""
    home = str(binary.home)

    def sent() -> Any:
        result = run(binary, "record-land", "--home", home, env=TRUST)
        said = json.loads(result.stdout)
        return said["slot"] == 1 and said

    return until(sent, "a free slot")


def waiting(binary: Binary) -> list[Path]:
    return list(binary.home.glob("profile-spool/pending/*/*.jsonl"))


def talked(binary: Binary, prompt: str, answer: str) -> None:
    hook(binary, "UserPromptSubmit", prompt=prompt)
    hook(binary, "Stop", last_assistant_message=answer)
    until(lambda: not waiting(binary), "the turn to arrive")


def turns(host: SealedHost) -> list[int]:
    """The numbers of the turns that came to their end."""
    return [said["turn"] for said in host.says("history") if "turn" in said]


def test_what_one_computer_writes_another_one_knows(
    binary: Binary, desk: Binary, host: SealedHost
) -> None:
    for one in (binary, desk):
        signed_in(one, host)
    wrote(binary, "/project/plan", "Ship the giraffe page.")
    wrote(binary, "/me/likes", "Tea, not coffee.")
    assert "Ship the giraffe page." in shown(desk, "/project/plan")
    wrote(desk, "/project/plan", "Ship the okapi page.")
    later(binary)
    assert "Ship the okapi page." in shown(binary, "/project/plan")
    assert "Tea, not coffee." in shown(desk, "/me/likes")
    # Somebody with the keys reads it all from the design alone.
    said = [one for one in host.says("memory") if one["do"] == "write"]
    assert {(one["path"], one["version"], one["content"]) for one in said} == {
        ("plan", 1, "Ship the giraffe page."),
        ("plan", 2, "Ship the okapi page."),
        ("likes", 1, "Tea, not coffee."),
    }
    assert {one["project"] for one in host.index() if one["do"] == "project"} > {
        PROJECT
    }
    # And whoever keeps it reads nothing.
    assert not host.holds("giraffe", "okapi", "coffee", "plan", "likes", PROJECT)


def test_a_conversation_goes_on_at_another_computer(
    binary: Binary, desk: Binary, host: SealedHost
) -> None:
    for one in (binary, desk):
        signed_in(one, host)
    talked(binary, "Draw a zebra.", "The zebra is drawn.")
    began = hook(desk, "SessionStart", source="startup").stdout
    assert "Draw a zebra." in began and "The zebra is drawn." in began
    talked(desk, "Now a heron.", "The heron stands.")
    # Each computer has a conversation of its own, and both know both.
    assert turns(host) == [1, 1]
    later(binary)
    found = run(binary, "search", "heron", env=TRUST)
    assert "Now a heron." in found.stdout, found.stderr
    assert not host.holds("zebra", "heron")


def test_what_is_erased_is_gone_from_the_host_and_from_the_other_computer(
    binary: Binary, desk: Binary, host: SealedHost
) -> None:
    for one in (binary, desk):
        signed_in(one, host)
    wrote(binary, "/project/keys", "the walrus opens")
    assert "walrus" in shown(desk, "/project/keys")
    done = memory(binary, "redact", "/project/keys")
    assert done.returncode == 0, done.stderr
    assert "walrus" not in json.dumps(host.says("memory"))
    later(desk)
    assert "walrus" not in shown(desk, "/project/keys")
    sealed = Path(desk.environment()["NEOSIAN_HOME"], "sealed")
    files = [file for file in sealed.rglob("*") if file.is_file()]
    assert files and not any(b"walrus" in file.read_bytes() for file in files)


@pytest.mark.parametrize("away", [429, 500, 503])
def test_without_the_host_one_reads_and_what_was_said_waits(
    binary: Binary, host: SealedHost, away: int
) -> None:
    signed_in(binary, host)
    wrote(binary, "/project/plan", "Ship it.")
    talked(binary, "First.", "Done.")
    host.away = away
    later(binary)
    assert "Ship it." in shown(binary, "/project/plan")
    refused = memory(binary, "create", "/project/plan", "--content", "Changed.")
    assert refused.returncode != 0 and "Nothing was changed" in refused.stderr
    hook(binary, "UserPromptSubmit", prompt="On the train.")
    hook(binary, "Stop", last_assistant_message="Kept.")
    sends(binary)
    assert turns(host) == [1] and waiting(binary)
    host.away = None
    assert run(binary, "record", "retry", env=TRUST).returncode == 0
    sends(binary)
    assert turns(host) == [1, 2] and not waiting(binary)
    assert "Ship it." in shown(binary, "/project/plan")


def test_a_computer_that_was_removed_reads_nothing_new(
    binary: Binary, desk: Binary, host: SealedHost
) -> None:
    for one in (binary, desk):
        signed_in(one, host)
    wrote(binary, "/project/plan", "Before.")
    assert "Before." in shown(desk, "/project/plan")
    # The person removes the other one: a new generation, sealed to the first one alone.
    public, old = next(iter(host.sealed.items()))
    host.ada.seeds.append(os.urandom(32))
    host.sealed[public] = host.ada.keyring(public, host.proofs[public])
    later(binary)
    wrote(binary, "/project/plan", "After.")
    assert [one["number"] for one in host.index() if one["do"] == "key"].count(2) >= 1
    later(desk)
    refused = memory(desk, "view", "/project/plan")
    assert refused.returncode != 0 and "newest keys" in refused.stderr
    assert host.sealed[public] != old


def test_an_older_computer_is_told_why(binary: Binary, host: SealedHost) -> None:
    host.is_full = False
    signed_in(binary, host)
    host.is_full = True
    refused = memory(binary, "view", "/project/plan")
    assert refused.returncode != 0 and "full encryption" in refused.stderr
