"""Memory and history with full encryption, on real files and against a host that keeps
what it cannot read."""

from __future__ import annotations

import json
import os
import subprocess
from collections.abc import Callable, Iterator
from contextlib import contextmanager, suppress
from pathlib import Path
from typing import Any

import pytest

from tests.contract.chat_support import signed_in
from tests.contract.profile_support import run
from tests.contract.sealed_support import PROJECT, SealedHost, sealed_host, turned_off
from tests.contract.support import Binary
from tests.contract.test_machine_login import TRUST
from tests.contract.test_profile_capture import until

pytestmark = pytest.mark.contract

DUE, LATER = "2026-01-02T09:00:00Z", "2045-01-02T09:00:00Z"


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


def landing(binary: Binary) -> list[Path]:
    """What a host's answers made its turns wait for."""
    return list(binary.home.glob("spool/landing/*.json"))


def at_once(binary: Binary) -> None:
    """As if the minute were over that a turn waits after the host said no."""
    done = run(binary, "record", "retry", env=TRUST)
    assert done.returncode == 0, done.stderr


def has(binary: Binary, word: bytes) -> bool:
    """Whether the files of this computer have a word. They may change meanwhile."""
    for file in Path(binary.environment()["NEOSIAN_HOME"], "sealed").rglob("*"):
        with suppress(FileNotFoundError, IsADirectoryError):
            if word in file.read_bytes():
                return True
    return False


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
    assert has(desk, b"keys") and not has(desk, b"walrus")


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
    # Nothing tells this computer, until the host refuses what it says with the old keys.
    talked(binary, "First.", "Done.")
    wrote(binary, "/project/plan", "After.")
    assert turns(host) == [1]
    assert [one["number"] for one in host.index() if one["do"] == "key"].count(2) >= 2
    later(desk)
    refused = memory(desk, "view", "/project/plan")
    assert refused.returncode != 0 and "newest keys" in refused.stderr
    assert host.sealed[public] != old


def test_the_host_hears_when_a_reminder_is_due_and_nothing_else(
    binary: Binary, host: SealedHost
) -> None:
    """It sends the email that one is due, while every computer is off."""
    signed_in(binary, host)

    def remind(body: str, whom: str, due: str, *args: str) -> str:
        send = ("messages", "send", "--json", "--body", body, "--for", whom)
        done = run(binary, *send, "--due-at", due, *args, env=TRUST)
        assert done.returncode == 0, done.stderr
        return str(json.loads(done.stdout)["data"]["id"])

    once = remind("Call the giraffe", "user", DUE)
    daily = ("--repeat", "daily", "--timezone", "Europe/Paris")
    each_day = remind("Feed the zebra", "user", LATER, *daily)
    remind("Draw the okapi", "agent", DUE)
    assert host.dates.keys() == {once, each_day}
    assert host.dates[once] == {"due_at": DUE}
    rule = host.dates[each_day].pop("repeat")
    assert host.dates[each_day] == {"due_at": LATER}
    assert rule.keys() <= {"every", "timezone", "first", "until", "date", "missed"}
    at = (f"{once}.1", "--session", "worker", "--outcome", "zebra")
    done = run(binary, "messages", "complete", *at, env=TRUST)
    assert done.returncode == 0, done.stderr
    assert host.dates[once] is None
    assert not host.holds("giraffe", "zebra", "okapi", "claude")


def test_a_new_computer_fetches_by_itself_what_there_is(
    binary: Binary, desk: Binary, host: SealedHost
) -> None:
    signed_in(binary, host)
    wrote(binary, "/project/plan", "Ship the giraffe page.")
    talked(binary, "Draw a zebra.", "The zebra is drawn.")
    signed_in(desk, host)
    until(lambda: has(desk, b"giraffe") and has(desk, b"zebra"), "all of it")


def test_a_long_history_keeps_nobody_waiting(
    binary: Binary, desk: Binary, host: SealedHost
) -> None:
    signed_in(binary, host)
    wrote(binary, "/project/plan", "Ship the giraffe page.")
    for number in range(8):
        talked(binary, f"Draw zebra {number}.", "The zebra is drawn.")
    host.few, host.slow = (1, 1.0)
    signed_in(desk, host)
    refused = run(desk, "search", "zebra", env=TRUST)
    assert refused.returncode != 0 and "still on their way" in refused.stderr
    began = hook(desk, "SessionStart", source="startup").stdout
    assert "still on their way" in began and "plan" in began
    assert "giraffe" in shown(desk, "/project/plan")
    host.few, host.slow = (1_000, 0)
    until(lambda: run(desk, "search", "zebra", env=TRUST).returncode == 0, "all of it")
    assert "Draw zebra 7." in hook(desk, "SessionStart", source="startup").stdout


@contextmanager
def agent(binary: Binary) -> Iterator[Callable[[dict[str, Any]], tuple[str, bool]]]:
    """An agent's program, which starts neosian once and keeps it: what the memory tool
    answers, and whether it failed."""
    process = subprocess.Popen(
        [str(binary.executable), "mcp", "--actor", "mcp:claude-code"],
        cwd=binary.directory,
        env={**binary.environment(), **TRUST},
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
    )
    assert process.stdin is not None and process.stdout is not None
    given, said = process.stdin, process.stdout

    def call(method: str, params: dict[str, Any]) -> Any:
        request = {"jsonrpc": "2.0", "id": 1, "method": method, "params": params}
        given.write(json.dumps(request) + "\n")
        given.flush()
        return json.loads(said.readline())["result"]

    def ask(arguments: dict[str, Any]) -> tuple[str, bool]:
        result = call("tools/call", {"name": "memory", "arguments": arguments})
        return result["content"][0]["text"], result["isError"]

    with process:
        call("initialize", {})
        yield ask
        given.close()


def test_a_computer_that_was_signed_in_before_goes_along(
    binary: Binary, desk: Binary, host: SealedHost
) -> None:
    host.is_full = False
    signed_in(binary, host)
    signed_in(desk, host)
    with agent(desk) as ask:
        assert ask({"command": "view", "path": "/"})[1] is False
        host.is_full, host.etag = True, '"2"'
        # The next program that opens memory asks what this computer has now.
        wrote(binary, "/project/plan", "Ship it.")
        assert "Ship it." in shown(binary, "/project/plan")
        talked(binary, "Draw a zebra.", "The zebra is drawn.")
        assert turns(host) == [1]
        # One that has been open all the time goes on without a word about it.
        assert "only you can read" in run(binary, "status", env=TRUST).stdout
        text, failed = ask({"command": "view", "path": "/project/plan"})
        assert not failed and "Ship it." in text, text
        made = {"command": "create", "path": "/project/desk", "content": "From here."}
        assert ask(made)[1] is False
    later(binary)
    assert "From here." in shown(binary, "/project/desk")


def test_a_computer_goes_along_when_the_person_turns_it_off_again(
    binary: Binary, desk: Binary, host: SealedHost, tmp_path: Path
) -> None:
    for one in (binary, desk):
        signed_in(one, host)
    wrote(binary, "/project/plan", "Ship the giraffe page.")
    assert "giraffe" in shown(desk, "/project/plan")
    with agent(desk) as ask:
        # The browser reads the logs now. What an agent says waits on its computer.
        host.away, host.why = 503, "account_moving"
        made = {"command": "create", "path": "/project/desk", "content": "From here."}
        text, failed = ask(made)
        assert failed and "changing the encryption" in text, text
        hook(binary, "UserPromptSubmit", prompt="Draw a zebra.")
        hook(binary, "Stop", last_assistant_message="The zebra is drawn.")
        sends(binary)
        assert waiting(binary)
        with turned_off(host, binary, tmp_path / "host"):
            # One that has been open all the time goes on without a word about it.
            text, failed = ask(made)
            assert not failed, text
            # A command hears it once, and is right from then on.
            later(binary)
            refused = memory(binary, "view", "/project/desk")
            assert refused.returncode != 0 and "once more" in refused.stderr
            assert "From here." in shown(binary, "/project/desk")
            # What waited goes to the store that the host can read.
            at_once(binary)
            talked(binary, "And an okapi.", "It is drawn.")
            found = run(binary, "search", "zebra", env=TRUST)
            assert found.returncode == 0 and "Draw a zebra." in found.stdout
            for one in (binary, desk):
                assert "only you can read" not in run(one, "status", env=TRUST).stdout
                assert not has(one, b"giraffe"), "the copy of the logs is gone"
            assert host.logs == {}, "nobody begins an index that no browser reads"


def test_a_turn_that_was_on_its_way_goes_to_the_host_when_it_is_turned_off(
    binary: Binary, host: SealedHost, tmp_path: Path
) -> None:
    signed_in(binary, host)
    talked(binary, "Draw a zebra.", "The zebra is drawn.")
    hook(binary, "UserPromptSubmit", prompt="And an okapi.")
    with turned_off(host, binary, tmp_path / "host"):
        # Nothing of this computer has asked the host since.
        hook(binary, "Stop", last_assistant_message="The okapi is drawn.")
        sends(binary)
        # It may be there by now. Where it is not, it waits a minute and no longer.
        records = [json.loads(one.read_text()) for one in landing(binary)]
        assert all(one["block"] is None for one in records)
        at_once(binary)
        sends(binary)
        until(lambda: not waiting(binary), "the turn to arrive")
        found = run(binary, "search", "okapi", env=TRUST)
        assert "And an okapi." in found.stdout, found.stderr
