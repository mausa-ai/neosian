"""Whom a reminder is for, how it comes back, and what being shown leaves open:
a person's is told in the person's own turns, and work that a session claimed is
told to it again after a compaction."""

from __future__ import annotations

import json
import re
import time
from datetime import UTC, datetime, timedelta
from typing import Any

import pytest

from tests.contract.profile_support import rpc, run
from tests.contract.support import Binary
from tests.contract.test_reminders import (
    PROMPT,
    START,
    TOOL,
    local,
    messages,
    said,
    send as sent,
)

NOTICES = (
    '[neosian chat] An agent of "Ada" wrote to you in chat c.',
    "<task-notification>\n<status>completed</status>\n</task-notification>",
)
WORK: dict[str, Any] = {"tool_name": "Bash", "tool_input": {}, "tool_response": "ok"}


def ago(**since: float) -> str:
    return (datetime.now(UTC) - timedelta(**since)).isoformat()


def send(binary: Binary, body: str, whom: str, *args: str) -> str:
    due = () if "--due-at" in args else ("--due-at", ago(hours=1))
    return sent(binary, body, "--for", whom, *due, *args)


def identity(text: str) -> str:
    found = re.search(r"session identity: ([^;]+);", text)
    assert found, text
    return found[1]


def refused(binary: Binary, command: str, *args: str) -> str:
    at = ("--profile", "portable", "--json")
    answer = json.loads(run(binary, "messages", command, *at, *args).stdout)
    assert answer["success"] is False, answer
    error: str = answer["error"]
    return error


def test_a_reminder_has_to_say_whom_it_is_for(binary: Binary) -> None:
    local(binary)
    for due in ({"due_at": ago(hours=-1)}, {"delay_seconds": 60}):
        call = {"command": "send", "scope": "/project", "body": "Pay the rent", **due}
        error = json.dumps(rpc(binary, [("messages", call)])[-1])
        assert "for=user" in error and "for=agent" in error
        call["for"] = "agent"
        saved = json.dumps(rpc(binary, [("messages", call)])[-1])
        assert '\\"for\\": \\"agent\\"' in saved
    # A message without a due time needs none, and neither does a script's
    # command from before. Both keep the form they had.
    for due_at in ((), ("--due-at", ago(hours=1))):
        plain = messages(binary, "view", "--message-id", sent(binary, "Hello", *due_at))
        assert "for" not in plain and "repeat" not in plain
    wake = ("--for", "user", "--delay-seconds", "60", "--delivery", "wake")
    assert "never starts a turn" in refused(binary, "send", "--body", "x", *wake)


@pytest.mark.parametrize("notice", NOTICES)
def test_the_persons_are_told_only_in_a_turn_the_person_started(
    binary: Binary, notice: str
) -> None:
    local(binary)
    session = identity(said(binary, START))
    mine = send(binary, "Call the bank", "user")
    send(binary, "Update the packages", "agent")
    text = said(binary, PROMPT, prompt=notice)
    assert "Update the packages" in text and "Call the bank" not in text
    assert said(binary, TOOL, **WORK) == ""
    # Nobody may be there to read that they were told.
    at = ("--message-id", mine, "--occurrence", "1", "--session", session)
    assert "did not start this turn" in refused(binary, "ack", *at)
    text = said(binary, PROMPT, prompt="Good morning")
    assert "Call the bank" in text and "Update the packages" not in text
    assert " for the user," in text
    run(binary, "messages", "ack", "--profile", "portable", *at)
    assert "Call the bank" not in said(binary, START, "another")


def test_after_three_sessions_it_is_only_counted(binary: Binary) -> None:
    local(binary)
    old = send(binary, "Sort the photos", "user")
    for session in ("one", "two", "three"):
        assert "Sort the photos" in said(binary, START, session)
    assert "Sort the photos" not in said(binary, START, "four")
    assert "Sort the photos" in said(binary, START, "one")
    send(binary, "Renew the passport", "user")
    text = said(binary, PROMPT, "four")
    assert "Renew the passport" in text and "Sort the photos" not in text
    assert "(1 more are due" in said(binary, START, "five")
    # Put off, it is a new one to every session.
    at = ("--message-id", old, "--occurrence", "1")
    messages(binary, "snooze", *at, "--delay-seconds", "1", "--outcome", "No time")
    time.sleep(1.2)
    assert "Sort the photos" in said(binary, START, "six")


def test_one_that_repeats_moves_on_and_says_what_was_missed(binary: Binary) -> None:
    local(binary)
    weekly = ("--repeat", "weekly", "--timezone", "Europe/Paris")
    message = send(
        binary, "Check the backup", "agent", *weekly, "--due-at", ago(days=15)
    )
    text = said(binary, START)
    assert "weekly, 2 before it not completed" in text and "occurrence=3" in text
    [item] = messages(binary, "list")["items"]
    assert (item["occurrence"], item["repeat"]["missed"]) == (3, 2)
    at = ("--message-id", message, "--occurrence", "3")
    token = messages(binary, "claim", *at)["claim_token"]
    done = ("--token", token, "--outcome", "It is there")
    after = messages(binary, "complete", *at, *done)
    assert (after["status"], after["repeat"]["missed"]) == ("open", 0)
    left = datetime.fromisoformat(after["due_at"]) - datetime.now(UTC)
    assert timedelta(days=5, hours=22) < left < timedelta(days=6, hours=2)
    assert messages(binary, "list", "--status", "open")["items"] == []
    assert len(messages(binary, "list", "--status", "scheduled")["items"]) == 1
    messages(binary, "cancel", "--message-id", message, "--occurrence", "4")
    assert messages(binary, "list", "--status", "scheduled")["items"] == []


def test_what_the_person_did_needs_no_claim(binary: Binary) -> None:
    local(binary)
    message = send(binary, "Pay the rent", "user")
    at = ("--message-id", message, "--occurrence", "1")
    messages(binary, "ack", *at)
    done = ("--outcome", "They paid it")
    messages(binary, "claim", *at)
    other = ("--session", "other")
    assert "claim token" in refused(binary, "complete", *at, *done, *other)
    token = messages(binary, "view", "--message-id", message)["claim_token"]
    messages(binary, "release", *at, "--token", token)
    assert messages(binary, "complete", *at, *done)["status"] == "done"
    work = ("--message-id", send(binary, "Check it", "agent"), "--occurrence", "1")
    assert "claim token" in refused(binary, "complete", *work, *done, *other)


def test_the_rule_of_a_repeat_is_checked(binary: Binary) -> None:
    local(binary)
    at = ("--body", "x", "--for", "user")
    daily = ("--repeat", "daily")
    assert "the first date" in refused(binary, "send", *at, *daily)
    soon = (*at, "--delay-seconds", "60")
    assert "belong to repeat" in refused(binary, "send", *soon, "--until", "2099-01-01")
    for wrong in (("--timezone", "Mars/Base"), ("--until", "2020-01-01")):
        assert refused(binary, "send", *soon, *daily, *wrong)
    named = messages(binary, "send", *soon, *daily)["repeat"]["timezone"]
    assert named


def test_work_that_failed_becomes_a_reminder_for_the_person(binary: Binary) -> None:
    local(binary)
    message = send(binary, "Renew the certificate", "agent")
    at = ("--message-id", message, "--occurrence", "1")
    token = messages(binary, "claim", *at)["claim_token"]
    why = ("--token", token, "--failed", "--outcome", "The login has expired")
    assert messages(binary, "complete", *at, *why)["status"] == "done"
    [told] = messages(binary, "list")["items"]
    assert told["for"] == "user" and told["id"] != message
    assert "The login has expired" in told["body"]
    assert "Renew the certificate" in said(binary, PROMPT)


def test_claimed_work_is_told_again_after_a_compaction(binary: Binary) -> None:
    local(binary)
    message = send(binary, "Clean the disk", "agent")
    session = identity(said(binary, START))
    at = ("--message-id", message, "--occurrence", "1", "--session", session)
    claimed = run(binary, "messages", "claim", "--profile", "portable", "--json", *at)
    token = json.loads(json.loads(claimed.stdout)["data"])["claim_token"]
    assert "Clean the disk" not in said(binary, PROMPT, prompt="Go on")
    text = said(binary, START, source="compact")
    assert "Clean the disk" in text and token in text
    assert "Clean the disk" not in said(binary, START, "another")
    finished = ("--token", token, "--outcome", "Clean")
    run(binary, "messages", "complete", "--profile", "portable", *at, *finished)
    assert "Clean the disk" not in said(binary, START, source="compact")
