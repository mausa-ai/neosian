"""A stand-in for Pi 1.7.0's headless command (X5a, X7a): `pi -p --mode
json` with the prompt on stdin, and `pi --agent-dir DIR auth check --json
--model M`. It logs its argv, its stdin and the variables a child must or
must not hold to the test's collector, writes its session file where Pi
would, takes the lock Pi takes on its credential store to read it
(`auth.json.lock` in the agent directory; refused, it ends with exit 1, as
Pi does, seen live), and replays the literal lines of a live turn
(`fixtures/harness/pi-read-turn.jsonl`, Pi 1.7.0 with a 2B Qwen behind
llama.cpp, from record/x7a-2026-11-29/probe/pi-direct-turn.jsonl,
scrubbed), changing only the session, the directory, the prompt and the
final text, or one field of a whole line. The retries are doc-derived
(`json.md`, the agent loop); no live turn retried. Captured: the session
header's shape and the missing-key failure, `no-key`
(record/investigation-2026-11-28/streams/pi-no-model.*), and the `auth
check` answers, ready (record/x7a-2026-11-29/probe) and signed out.

Words in the prompt choose a behavior: a turn with one tool round is the
default; `tool-error` (the tool's result is an error), `retry` (a failed
attempt, two retries, then success), `unsettled` (no `agent_settled`),
`length` (the last message stops at the output limit), `no-key`, `keyless`, `sleep:N`,
`leave` (a process left in the group), `writes` (benign writes to the paths
in $STANDIN_WRITES, with `$SESSION_DIR` expanded). $STANDIN_AUTH chooses the `auth check` answer: `in`,
`out` or `invalid`.
"""

from __future__ import annotations

import errno
import json
import os
import socket
import subprocess
import sys
import time
import uuid
from pathlib import Path
from typing import Any

WATCHED = (
    "NEOSIAN_HARNESS_CHILD",
    "NEOSIAN_HARNESS_SESSION",
    "NEOSIAN_HARNESS_PARENT",
    "NEOSIAN_CLIENT_TOKEN",
    "NEOSIAN_LOGIN_TOKEN",
    "NEOSIAN_SERVE_TOKEN",
    "NEOSIAN_POSTGRES_DSN",
)
NO_KEY = """Warning: No models available. Use /login to log into a provider via OAuth or API key. See:
  ~/.pi/agent/install/releases/1.7.0/node_modules/@earendil-works/pi-coding-agent/docs/providers.md
  ~/.pi/agent/install/releases/1.7.0/node_modules/@earendil-works/pi-coding-agent/docs/models.md
No API key found for the selected model.

Use /login to log into a provider via OAuth or API key. See:
  ~/.pi/agent/install/releases/1.7.0/node_modules/@earendil-works/pi-coding-agent/docs/providers.md
  ~/.pi/agent/install/releases/1.7.0/node_modules/@earendil-works/pi-coding-agent/docs/models.md
"""
AUTH = {
    "in": ({"status": "ready", "provider": "local", "authType": "api_key"}, 0),
    "out": (
        {
            "status": "not_ready",
            "provider": "anthropic",
            "reason": "credentials_not_configured",
        },
        1,
    ),
    "invalid": ({"status": "invalid", "provider": "nobody"}, 2),
}
USAGE = {"input": 10, "output": 2, "cacheRead": 0, "cacheWrite": 0, "totalTokens": 12}


def log(entry: dict[str, Any]) -> None:
    """One line through the test's collector (a stand-in under the macOS
    policy cannot write the test's directory)."""
    host, port = os.environ["STANDIN_LOG"].rsplit(":", 1)
    line = {"dir": os.environ["STANDIN_DIR"], "entry": entry}
    with socket.create_connection((host, int(port)), timeout=10) as connection:
        connection.sendall((json.dumps(line) + "\n").encode())
        connection.makefile("rb").readline()


def emit(event: dict[str, Any]) -> None:
    sys.stdout.write(json.dumps(event) + "\n")
    sys.stdout.flush()


def flag(argv: list[str], name: str) -> str | None:
    return argv[argv.index(name) + 1] if name in argv else None


def writes(argv: list[str]) -> dict[str, str]:
    """Benign writes to $STANDIN_WRITES, `$SESSION_DIR` there the session
    directory the child was given: `written`, or the error's name (EPERM is
    the macOS policy's refusal)."""
    results = {}
    session_dir = flag(argv, "--session-dir") or ""
    for name, path in json.loads(os.environ.get("STANDIN_WRITES", "{}")).items():
        path = path.replace("$SESSION_DIR", session_dir)
        try:
            Path(path).write_text("probe\n", encoding="utf-8")
            results[name] = "written"
        except OSError as error:
            results[name] = errno.errorcode.get(error.errno or 0, "error")
    return results


def assistant(content: list[dict[str, Any]], stop: str, **extra: Any) -> dict[str, Any]:
    return {
        "role": "assistant",
        "content": content,
        "api": "anthropic-messages",
        "provider": "anthropic",
        "model": "claude-sonnet-4-6",
        "usage": USAGE,
        "stopReason": stop,
        "timestamp": int(time.time() * 1000),
        **extra,
    }


def said(message: dict[str, Any]) -> list[dict[str, Any]]:
    return [
        {"type": "message_start", "message": message},
        {"type": "message_end", "message": message},
    ]


def answering(text: str, stop: str = "stop") -> list[dict[str, Any]]:
    """One assistant message streamed as deltas, then whole; the message is
    the last event's."""
    half = len(text) // 2
    deltas = [
        {
            "type": "message_update",
            "usage": USAGE,
            "assistantMessageEvent": {
                "type": "text_delta",
                "contentIndex": 0,
                "delta": piece,
            },
        }
        for piece in (text[:half], text[half:])
    ]
    message = assistant([{"type": "text", "text": text}], stop)
    return [{"type": "message_start", "message": message}, *deltas, *said(message)[1:]]


def tool_round(error: bool) -> list[dict[str, Any]]:
    call = {
        "type": "toolCall",
        "id": "call_01",
        "name": "read",
        "arguments": {"path": "note.txt"},
    }
    text = "ENOENT: no such file, note.txt" if error else "banana\nsecond line"
    result = {"content": [{"type": "text", "text": text}], "details": {}}
    message = assistant([{"type": "text", "text": "Reading it."}, call], "toolUse")
    end = {
        "type": "tool_execution_end",
        "toolCallId": "call_01",
        "toolName": "read",
        "result": result,
        "isError": error,
        "durationMs": 3,
    }
    tool_result = {
        "role": "toolResult",
        "toolCallId": "call_01",
        "toolName": "read",
        "content": result["content"],
        "details": {},
        "isError": error,
        "timestamp": int(time.time() * 1000),
    }
    return [
        {"type": "turn_start"},
        *said(message),
        {
            "type": "tool_execution_start",
            "toolCallId": "call_01",
            "toolName": "read",
            "args": call["arguments"],
        },
        end,
        *said(tool_result),
        {"type": "turn_end", "message": message, "toolResults": [tool_result]},
    ]


def live(prompt: str, session: str, words: list[str]) -> list[dict[str, Any]]:
    """The live turn, its prompt and final text replaced; `tool-error`,
    `length` and `unsettled` change one field or drop one line."""
    path = Path(os.environ["STANDIN_FIXTURES"]) / "pi-read-turn.jsonl"
    text = path.read_text().replace("/workspace", os.getcwd())
    answer = json.dumps(f"echo: {prompt}")
    text = text.replace('"text": "banana"}', f'"text": {answer}}}')
    text = text.replace('"delta": "banana"', f'"delta": {answer}')
    if "length" in words:
        text = text.replace('"stopReason": "stop"', '"stopReason": "length"')
    if "tool-error" in words:
        text = text.replace(
            "banana split\\nsecond line\\n", "ENOENT: no such file, note.txt"
        )
    events = [json.loads(line) for line in text.splitlines()]
    for event in events:
        message = event.get("message") or {}
        if event["type"] == "session":
            event["id"] = session
        if message.get("role") == "user":
            message["content"][0]["text"] = prompt
        if "tool-error" in words and event["type"] == "tool_execution_end":
            event["isError"] = True
        if "tool-error" in words and message.get("role") == "toolResult":
            message["isError"] = True
    if "unsettled" in words:
        events = [event for event in events if event["type"] != "agent_settled"]
    return [event for event in events if event["type"] != "session"]


def stream(prompt: str, words: list[str]) -> list[dict[str, Any]]:
    user = {"role": "user", "content": prompt, "timestamp": int(time.time() * 1000)}
    events: list[dict[str, Any]] = [{"type": "agent_start"}, {"type": "turn_start"}]
    events += said(user)
    if "retry" in words:
        failed = assistant([], "error", errorMessage="529 overloaded")
        for attempt in (1, 2):
            events += said(failed)
            events += [{"type": "agent_end", "messages": [failed], "willRetry": True}]
            events.append(
                {
                    "type": "auto_retry_start",
                    "attempt": attempt,
                    "maxAttempts": 3,
                    "delayMs": 1,
                    "errorMessage": "529 overloaded",
                }
            )
            events += [{"type": "agent_start"}]
    events += tool_round("tool-error" in words)
    events += [{"type": "turn_start"}]
    final = answering(f"echo: {prompt}", "length" if "length" in words else "stop")
    events += final
    if "retry" in words:
        events.append({"type": "auto_retry_end", "success": True, "attempt": 2})
    last = final[-1]["message"]
    events += [{"type": "turn_end", "message": last, "toolResults": []}]
    events += [{"type": "agent_end", "messages": [last], "willRetry": False}]
    if "unsettled" not in words:
        events.append({"type": "agent_settled", "aborted": False})
    return events


def session_file(argv: list[str], prompt: str) -> dict[str, Any]:
    """The session header, its file written as Pi writes it: a new file
    named for `--session-id` in `--session-dir`, or the `--session` file,
    which Pi starts as a new session of a new ID when it is absent."""
    named = flag(argv, "--session")
    stamp = time.strftime("%Y-%m-%dT%H-%M-%S-000Z", time.gmtime())
    if named is not None and Path(named).exists():
        path = Path(named)
        header: dict[str, Any] = json.loads(
            path.read_text(encoding="utf-8").splitlines()[0]
        )
    else:
        session = flag(argv, "--session-id") or str(uuid.uuid4())
        directory = Path(flag(argv, "--session-dir") or ".")
        path = Path(named) if named else directory / f"{stamp}_{session}.jsonl"
        header = {"type": "session", "version": 3, "id": session}
        header |= {"timestamp": stamp, "cwd": os.getcwd()}
        with path.open("x", encoding="utf-8") as handle:
            handle.write(json.dumps(header) + "\n")
    message = {"role": "user", "content": prompt}
    entry: dict[str, Any] = {"type": "message", "id": uuid.uuid4().hex[:8]}
    entry |= {"parentId": None, "message": message}
    with path.open("a", encoding="utf-8") as handle:
        handle.write(json.dumps(entry) + "\n")
    return dict(header)


def main() -> int:
    argv = sys.argv[1:]
    env = {name: os.environ.get(name) for name in WATCHED}
    if "auth" in argv and "check" in argv:
        answer, code = AUTH[os.environ.get("STANDIN_AUTH", "in")]
        log({"program": "pi", "auth": argv, "env": env})
        print(json.dumps(answer))
        return code
    prompt = sys.stdin.read()
    words = prompt.split()
    entry: dict[str, Any] = {"program": "pi", "argv": argv, "stdin": prompt}
    entry |= {"pid": os.getpid(), "cwd": os.getcwd(), "env": env}
    if "writes" in words:
        entry["writes"] = writes(argv)
    if "leave" in words:
        entry["left"] = subprocess.Popen(["sleep", "300"]).pid
    if "no-key" in words or "keyless" in words:
        session = flag(argv, "--session-id") or str(uuid.uuid4())
        header = {"type": "session", "version": 3, "id": session}
        emit(header | {"timestamp": "2026-11-28T21:09:13.378Z", "cwd": os.getcwd()})
        # `no-key` is the capture of a Pi with no provider at all; `keyless`
        # keeps only its missing-key part, as for a provider without a key.
        said = NO_KEY if "no-key" in words else NO_KEY[NO_KEY.index("No API key") :]
        sys.stderr.write(said)
        log(entry)
        return 1
    lock = Path(flag(argv, "--agent-dir") or ".") / "auth.json.lock"
    try:
        lock.mkdir()
        lock.rmdir()
    except OSError as error:
        log(entry | {"auth_lock": error.strerror})
        sys.stderr.write(f"Credential store read failed for local: {error.strerror}\n")
        return 1
    header = session_file(argv, prompt)
    log(entry)
    emit(header)
    for word in words:
        if word.startswith("sleep:"):
            time.sleep(float(word.split(":", 1)[1]))
    events = (
        stream(prompt, words)
        if "retry" in words
        else live(prompt, str(header["id"]), words)
    )
    for event in events:
        emit(event)
    return 0


if __name__ == "__main__":
    sys.exit(main())
