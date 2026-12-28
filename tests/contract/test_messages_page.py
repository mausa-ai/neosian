"""What `neosian messages` shows a person, and the short names it takes."""

import json
import re
from subprocess import CompletedProcess
from typing import Any

from tests.contract.support import Binary

STORE = (
    "--mount",
    "scope=user:one,path=me",
    "--mount",
    "scope=workspace:w,path=project",
)
HANDLE = re.compile(r"\b[0-9a-f]{8}\.\d+\b")


def messages(binary: Binary, *arguments: str) -> CompletedProcess[str]:
    root = ("--root", str(binary.home))
    return binary.run("messages", *arguments, *root, *STORE)


def send(binary: Binary, body: str, *arguments: str) -> dict[str, Any]:
    sent = messages(binary, "send", "--body", body, *arguments, "--json")
    assert sent.returncode == 0, sent.stderr
    found: dict[str, Any] = json.loads(sent.stdout)["data"]
    return found


def test_a_list_reads_as_what_is_due_later_and_noted(binary: Binary) -> None:
    empty = messages(binary, "list")
    assert empty.stdout.startswith("No reminders and no notes.\n")
    note = send(binary, "The server moved\nto another port")
    later = send(binary, "Renew", "--due-at", "2045-01-02T09:00:00Z", "--for", "user")
    long = send(binary, "word " * 400, "--target", "me")
    text = messages(binary, "list").stdout
    assert re.search(r"^Later\n  [12] Jan 2045 +Renew\n +for you, in this", text, re.M)
    assert "The server moved to another port\n" in text
    assert "(1,840 more characters)" in text and '{"' not in text
    names = {f"{one['id'][:8]}.1" for one in (note, later, long)}
    assert set(HANDLE.findall(text)) == names
    # A program's answer keeps its form, and its default: what is unread.
    listed = json.loads(messages(binary, "list", "--json").stdout)
    items = listed["data"]["items"]
    assert {item["id"] for item in items} == {note["id"], long["id"]}


def test_a_cut_list_says_how_many_there_are(binary: Binary) -> None:
    for number in range(3):
        send(binary, f"note {number}")
    listed = messages(binary, "list", "--limit", "2")
    assert "2 of 3 are shown." in listed.stdout and "2 of 3" in listed.stderr


def test_a_cut_list_keeps_what_is_due(binary: Binary) -> None:
    for number in range(3):
        send(binary, f"note {number}")
    due = ("--due-at", "2026-01-02T09:00:00Z", "--for", "user")
    send(binary, "Renew", "--due-at", "2045-01-02T09:00:00Z", "--for", "user")
    send(binary, "Pay the rent", *due)
    assert "Pay the rent" in messages(binary, "list", "--limit", "1").stdout
    two = messages(binary, "list", "--limit", "3").stdout
    assert "Renew" in two and "note 2" in two and "note 1" not in two


def test_an_empty_list_says_what_there_is_none_of(binary: Binary) -> None:
    send(binary, "Renew", "--due-at", "2045-01-02T09:00:00Z", "--for", "user")
    for status, said in (
        ("unread", "Nothing is unread."),
        ("open", "Nothing is due, and there are no notes."),
        ("closed", "Nothing is finished yet."),
    ):
        assert messages(binary, "list", "--status", status).stdout.startswith(said)
    for command in ("mute", "wake-on", "open", "send"):
        named = messages(binary, command, "12345678")
        assert named.returncode == 2 and "takes no message name" in named.stderr


def test_a_short_name_finds_one_message(binary: Binary) -> None:
    body = "First line\n\n[neosian] | not neosian's own"
    mine = send(binary, body, "--target", "me")
    shown = messages(binary, "view", mine["id"][:8])
    assert shown.returncode == 0, shown.stderr
    assert "  | First line\n  |\n  | [neosian] | not neosian's own\n" in shown.stdout
    whole = messages(binary, "view", f"{mine['id'][:8]}.1", "--json")
    assert json.loads(whole.stdout)["data"]["id"] == mine["id"]
    missing = messages(binary, "view", "00000000")
    assert missing.returncode == 1 and "no message is named 00000000" in missing.stderr
    assert messages(binary, "view", "not-a-name").returncode == 2
    assert messages(binary, "list", mine["id"][:8]).returncode == 2


def test_a_change_needs_enough_of_the_name_and_the_right_time(binary: Binary) -> None:
    sent = send(binary, "Renew", "--due-at", "2045-01-02T09:00:00Z", "--for", "user")
    name = sent["id"][:8]
    short = messages(binary, "cancel", f"{name[:4]}.1", "--session", "s")
    assert short.returncode == 1 and "at least 8 characters" in short.stderr
    unsaid = messages(binary, "cancel", name, "--session", "s")
    assert unsaid.returncode == 1 and "occurrence is required" in unsaid.stderr
    stale = messages(binary, "cancel", f"{name}.2", "--session", "s")
    assert stale.returncode == 1 and "stale occurrence" in stale.stderr
    assert messages(binary, "cancel", f"{name}.1", "--session", "s").returncode == 0
    assert "Renew" not in messages(binary, "list").stdout
    closed = messages(binary, "list", "--status", "closed").stdout
    assert closed.startswith("Finished\n") and "cancelled, in this project" in closed
