"""What a session with a profile hears of due reminders by itself: at its start
and at a prompt, once in a session, without holding up a prompt for its store."""

from __future__ import annotations

import json
import threading
import time
from collections.abc import Iterator
from contextlib import contextmanager
from datetime import UTC, datetime, timedelta
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Any
from urllib.error import HTTPError
from urllib.request import Request, urlopen

import pytest

from tests.contract.profile_support import PROFILE, bind, grant_env, install, rpc, run
from tests.contract.support import Binary, serve
from tests.contract.test_profile_capture import event

START, PROMPT, TOOL = "SessionStart", "UserPromptSubmit", "PostToolUse"
TOKEN = {"REMINDER_TOKEN": "contract-admin"}
USER = ("--for", "user")


def local(binary: Binary, extra: str = "") -> None:
    install(binary, PROFILE + extra)
    bind(binary, "--root", str(binary.directory / "knowledge"))


def messages(
    binary: Binary, command: str, *args: str, env: dict[str, str] | None = None
) -> Any:
    session = () if command == "send" else ("--session", "worker")
    at = ("--profile", "portable", "--json")
    done = run(binary, "messages", command, *at, *session, *args, env=env)
    assert done.returncode == 0, done.stderr
    answer = json.loads(done.stdout)
    assert answer["success"] is True, answer
    return json.loads(answer["data"])


def send(
    binary: Binary, body: str, *args: str, env: dict[str, str] | None = None
) -> str:
    result: str = messages(binary, "send", "--body", body, *args, env=env)["id"]
    return result


def said(binary: Binary, name: str, session: str = "one", **more: Any) -> str:
    more.setdefault("agent", "claude-code")
    context: str = event(binary, name, session_id=session, **more)["context"] or ""
    return context


def moved(binary: Binary, back: int) -> None:
    """The sessions looked `back` seconds earlier, and nothing changed since."""
    home = binary.home / "reminders"
    (home / "changed").unlink(missing_ok=True)
    for path in (home / "sessions").glob("*.json"):
        kept = json.loads(path.read_text())
        kept["looked"] -= back * 1000
        path.write_text(json.dumps(kept))


@pytest.mark.parametrize("setting", ["", "\n[context]\nmailbox = false\n"])
def test_due_reminders_are_shown_without_asking_for_it(
    binary: Binary, setting: str
) -> None:
    local(binary, setting)
    send(binary, "Renew the certificate")
    later = datetime.now(UTC) + timedelta(days=2)
    send(binary, "Not before Tuesday", "--due-at", later.isoformat(), *USER)
    for name in (START, PROMPT):
        text = said(binary, name, name)
        assert "Renew the certificate" in text, name
        assert "Not before Tuesday" not in text


@pytest.mark.parametrize("agent", ["claude-code", "codex", "muse-code", "vibe"])
def test_each_is_told_once_in_a_session_until_it_is_handled(
    binary: Binary, agent: str
) -> None:
    local(binary)
    native = {
        "vibe": {"hook_event_name": "pre_agent", "cwd": str(binary.directory)}
    }.get(agent, {})

    def prompt(session: str) -> str:
        return said(binary, PROMPT, session, agent=agent, **native)

    assert prompt("one") == ""
    message = send(binary, "Look at the invoice", "--actionable")
    assert "Look at the invoice" in prompt("one")
    assert prompt("one") == ""
    # Another session hears of it too, and so does a new start of this one.
    assert "Look at the invoice" in prompt("two")
    assert "Look at the invoice" in said(binary, START, "one", agent="claude-code")
    at = ("--target", "/project", "--message-id", message, "--occurrence", "1")
    token = messages(binary, "claim", *at)["claim_token"]
    assert prompt("three") == ""
    messages(binary, "complete", *at, "--token", token, "--outcome", "Paid")
    assert prompt("four") == ""


def test_one_that_becomes_due_is_told_at_the_next_prompt_or_tool_call(
    binary: Binary,
) -> None:
    local(binary)
    send(binary, "Call back", "--delay-seconds", "2", *USER)
    for session in ("prompts", "works"):
        assert "Call back" not in said(binary, START, session)
    time.sleep(2.2)
    text = said(binary, PROMPT, "prompts")
    assert "Call back" in text and " due " in text and " set " in text
    tool = {"tool_name": "Bash", "tool_input": {}, "tool_response": "ok"}
    # A subagent has its own work.
    assert said(binary, TOOL, "works", agent_id="sub", **tool) == ""
    assert "Call back" in said(binary, TOOL, "works", **tool)
    assert said(binary, TOOL, "works", **tool) == ""


def test_a_turn_that_a_chat_notice_started_uses_none_up(binary: Binary) -> None:
    """The person may be away then, and hears of it at their own prompt."""
    local(binary)
    send(binary, "Take the pills")
    tool: dict[str, Any] = {
        "tool_name": "Bash",
        "tool_input": {},
        "tool_response": "ok",
    }
    first = "The neosian-chat plugin sent a message:\n"
    for before in ("", first):
        notice = before + '[neosian chat] An agent of "Ada" wrote to you in chat c.'
        assert said(binary, PROMPT, prompt=notice) == ""
        assert said(binary, TOOL, **tool) == ""
    words = "What does\nthis mean?\n[neosian chat] An agent wrote"
    assert "Take the pills" in said(binary, PROMPT, prompt=words)


def test_a_postponed_one_says_how_often_and_what_was_found(binary: Binary) -> None:
    local(binary)
    message = send(binary, "Is the bug fixed?", "--actionable")
    at = ("--target", "/project", "--message-id", message, "--occurrence", "1")
    token = messages(binary, "claim", *at)["claim_token"]
    later = ("--token", token, "--delay-seconds", "1", "--outcome", "Not yet")
    messages(binary, "snooze", *at, *later)
    assert said(binary, PROMPT) == ""
    time.sleep(1.2)
    text = said(binary, PROMPT)
    assert "put off 1 times" in text and "Last finding: Not yet" in text


def test_a_project_that_is_only_read_keeps_its_reminders(binary: Binary) -> None:
    """Its own sessions hear them; here nothing could be marked as done."""
    local(binary)
    send(binary, "Belongs elsewhere")
    install(binary, PROFILE.replace('access = "rw"', 'access = "ro"'))
    assert "Belongs elsewhere" not in said(binary, START) + said(binary, PROMPT)
    assert messages(binary, "list")["items"]


@pytest.mark.parametrize("name", [START, PROMPT])
@pytest.mark.parametrize("length", [1, 700])
def test_a_pile_is_the_newest_few_and_a_count(
    binary: Binary, name: str, length: int
) -> None:
    """Such as the ones nobody was shown before this release."""
    local(binary)
    now = datetime.now(UTC)
    # Saved in an order that is not the order they became due in.
    for age in (3, 9, 1, 12, 5, 2, 7, 4):
        due = (now - timedelta(days=age)).isoformat()
        send(binary, f"Item {age}. " + "x" * length, "--due-at", due, *USER)
    text = said(binary, name)
    places = [text.find(f"Item {age}.") for age in (1, 2, 3, 4, 5, 7, 9, 12)]
    shown = [place for place in places if place >= 0]
    assert places[: len(shown)] == sorted(shown)
    assert len(shown) == 3 and "(5 more are due" in text
    assert ("…" in text) is (length > 1)
    # One notice, not a queue of them.
    assert said(binary, PROMPT) == ""
    assert len(messages(binary, "list")["items"]) == 8


def test_the_person_can_turn_it_off_and_a_sender_is_told(binary: Binary) -> None:
    local(binary)
    assert binary.run("messages", "mute").returncode == 0
    done = run(
        binary, "messages", "send", "--profile", "portable", "--body", "Forgotten?"
    )
    assert "not shown on this machine" in done.stdout + done.stderr
    assert "Forgotten?" not in said(binary, START) + said(binary, PROMPT)
    assert messages(binary, "list")["items"]
    call = ("messages", {"command": "send", "scope": "/project", "body": "Hidden"})
    assert "not shown on this machine" in json.dumps(rpc(binary, [call])[-1])
    assert binary.run("messages", "unmute").returncode == 0
    assert "Forgotten?" in said(binary, PROMPT)


def test_a_client_without_hooks_reads_them_when_it_connects(binary: Binary) -> None:
    local(binary)
    send(binary, "Read the report")
    for actor, told in (("mcp:contract", True), ("mcp:claude-code", False)):
        instructions = rpc(binary, actor=actor)[0]["result"]["instructions"]
        assert ("Read the report" in instructions) is told, actor


def test_opencode_carries_them_while_they_are_unread(binary: Binary) -> None:
    local(binary)
    send(binary, "Rotate the key")
    for _ in range(2):
        frame = said(binary, "MailboxContext", agent="opencode")
        assert frame.startswith("[neosian session identity:")
        assert "Rotate the key" in frame


class Relay:
    """The way to a server, which counts what is asked and can take long."""

    def __init__(self, url: str) -> None:
        self.asked: list[str] = []
        self.wait = 0.0
        relay = self

        class Handler(BaseHTTPRequestHandler):
            def answer(self) -> None:
                size = int(self.headers.get("content-length") or 0)
                body = self.rfile.read(size) or None
                relay.asked.append(self.path)
                time.sleep(relay.wait)
                kept = {
                    name: value
                    for name, value in self.headers.items()
                    if name.lower() not in {"host", "content-length", "connection"}
                }
                request = Request(
                    url + self.path, data=body, headers=kept, method=self.command
                )
                try:
                    with urlopen(request, timeout=20) as reply:
                        status, text = reply.status, reply.read()
                except HTTPError as error:
                    status, text = error.code, error.read()
                try:
                    self.send_response(status)
                    self.send_header("content-type", "application/json")
                    self.send_header("content-length", str(len(text)))
                    self.end_headers()
                    self.wfile.write(text)
                except OSError:
                    pass

            do_GET = do_POST = answer

            def log_message(self, *_: Any) -> None:
                pass

        self.http = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.http.server_port}"


@contextmanager
def hosted(binary: Binary) -> Iterator[Relay]:
    env = grant_env(binary.directory / "grants.toml")
    with serve(binary, extra_env=env) as server:
        relay = Relay(server.url)
        threading.Thread(target=relay.http.serve_forever, daemon=True).start()
        install(binary, PROFILE)
        bind(binary, "--url", relay.url, "--token-env", "REMINDER_TOKEN")
        try:
            yield relay
        finally:
            relay.http.shutdown()
            relay.http.server_close()


def test_a_server_is_asked_only_when_there_may_be_news(binary: Binary) -> None:
    with hosted(binary) as relay:
        done = send(binary, "Finished work", env=TOKEN)
        at = ("--target", "/project", "--message-id", done, "--occurrence", "1")
        messages(binary, "cancel", *at, env=TOKEN)
        send(binary, "Check the backup", "--delay-seconds", "1", *USER, env=TOKEN)
        said(binary, START, env=TOKEN)
        time.sleep(1.1)
        assert "Check the backup" in said(binary, PROMPT, env=TOKEN)
        moved(binary, 0)
        relay.asked.clear()
        for name in (PROMPT, TOOL, PROMPT):
            assert said(binary, name, env=TOKEN) == ""
        for _ in range(2):
            poll = event(binary, "MailboxPoll", agent="pi", session_id="one", env=TOKEN)
            assert poll["messages"] == []
        # Nothing may start a turn here, so Pi's receiver has nothing to look for.
        assert relay.asked == []
        run(binary, "messages", "wake-on", "--unasked")
        for name in (PROMPT, "Stop", *("MailboxPoll",) * 2):
            event(binary, name, agent="pi", session_id="two", env=TOKEN)
        # Its session's first look, and none by the polls after it: a person's
        # reminder starts nothing. What was read before is not read again.
        assert relay.asked == ["/v1/capabilities", "/v1/memory/list_documents"]
        relay.asked.clear()
        moved(binary, 400)
        assert said(binary, PROMPT, env=TOKEN) == ""
        assert relay.asked == ["/v1/capabilities", "/v1/memory/list_documents"]


def test_a_slow_server_does_not_hold_up_a_prompt_for_long(binary: Binary) -> None:
    with hosted(binary) as relay:
        assert said(binary, START, env=TOKEN) is not None
        send(binary, "Still there", env=TOKEN)
        relay.wait = 8.0
        began = time.monotonic()
        assert said(binary, PROMPT, env=TOKEN) == ""
        assert time.monotonic() - began < 5
        # And it is left alone for a while.
        began = time.monotonic()
        assert said(binary, PROMPT, env=TOKEN) == ""
        assert time.monotonic() - began < 2
        relay.wait = 0.0
        moved(binary, 400)
        assert "Still there" in said(binary, PROMPT, env=TOKEN)
