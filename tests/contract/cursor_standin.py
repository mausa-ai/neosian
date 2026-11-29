"""A stand-in for Cursor CLI 2026.09.10-fd3934a's headless command (X5b):
`cursor-agent -p --output-format stream-json ...` with the prompt on stdin,
`cursor-agent models` and `cursor-agent status`. It logs its argv, its stdin
and the variables a child must or must not hold to the test's collector,
writes its chat store where Cursor would, and prints a stream.

Source-derived: Cursor's stored sign-in on the machine this was built on is
stale, so no turn was captured. The stream follows the installed print
handler (`1186.index.js`): `system`/`init`, the user message, `tool_call`
started and completed (the call in protobuf JSON form), complete assistant
chunks, and `result` only on success; a failure goes to stderr with exit 1.
Captured: the in-turn and `models` sign-in failures
(record/investigation-2026-11-28/streams/cursor-agent-auth-error.txt and
record/x5b-2026-11-28/captures), and that `status` calls a stale sign-in
signed in.

Words in the prompt choose a behavior: a turn with one tool round is the
default; `no-result`, `changed-chat` (the result names another chat),
`failed-result` (a result that says error), `auth-fail`, `sleep:N`, `writes`
(benign writes and reads of $STANDIN_WRITES and $STANDIN_READS, with
`$CHAT_DIR` expanded). $STANDIN_AUTH chooses the `models` answer: `in`,
`stale` or `network`.
"""

from __future__ import annotations

import errno
import hashlib
import json
import os
import socket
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
    "NODE_DISABLE_COMPILE_CACHE",
)
TURN_SIGNED_OUT = (
    "Error: Authentication required. Please run 'agent login' first, "
    "or set CURSOR_API_KEY environment variable.\n"
)
MODELS = {
    "in": ("Available models\n\nauto - Auto (current)\ngpt-5 - GPT-5\n", "", 0),
    "stale": (
        "",
        "Error: Authentication required. Run 'agent login', pass "
        "--api-key/--auth-token, or set CURSOR_API_KEY/CURSOR_AUTH_TOKEN.\n",
        1,
    ),
    "network": ("", "Failed to load models: getaddrinfo ENOTFOUND api2.cursor.sh\n", 1),
}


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


def config_root() -> Path:
    named = os.environ.get("CURSOR_CONFIG_DIR", "").strip()
    xdg = os.environ.get("XDG_CONFIG_HOME", "").strip()
    if named:
        return Path(named)
    return Path(xdg) / "cursor" if xdg else Path.home() / ".cursor"


def chat_dir(workspace: str, chat: str) -> Path:
    digest = hashlib.md5(workspace.encode()).hexdigest()
    return config_root() / "chats" / digest / chat


def probes(chat: Path) -> dict[str, str]:
    """Writes to $STANDIN_WRITES and reads of $STANDIN_READS: `written` or
    `read`, or the error's name (EPERM is the macOS policy's refusal)."""
    results = {}
    for name, path in json.loads(os.environ.get("STANDIN_WRITES", "{}")).items():
        try:
            Path(path.replace("$CHAT_DIR", str(chat))).write_text("probe\n")
            results[name] = "written"
        except OSError as error:
            results[name] = errno.errorcode.get(error.errno or 0, "error")
    for name, path in json.loads(os.environ.get("STANDIN_READS", "{}")).items():
        try:
            Path(path).read_text()
            results[name] = "read"
        except OSError as error:
            results[name] = errno.errorcode.get(error.errno or 0, "error")
    return results


def stream(chat: str, prompt: str, words: list[str]) -> list[dict[str, Any]]:
    def tool(subtype: str) -> dict[str, Any]:
        call: dict[str, Any] = {"args": {"path": "note.txt", "limit": 0}}
        if subtype == "completed":
            content = {"content": "banana\nsecond line", "totalLines": 2}
            call["result"] = {"success": content}
        return {
            "type": "tool_call",
            "subtype": subtype,
            "call_id": "toolu_01",
            "tool_call": {"readToolCall": call},
            "model_call_id": "m1",
            "session_id": chat,
            "timestamp_ms": int(time.time() * 1000),
        }

    def said(role: str, text: str) -> dict[str, Any]:
        message = {"role": role, "content": [{"type": "text", "text": text}]}
        return {"type": role, "message": message, "session_id": chat}

    events = [
        {
            "type": "system",
            "subtype": "init",
            "apiKeySource": "login",
            "cwd": os.getcwd(),
            "session_id": chat,
            "model": "Auto",
            "permissionMode": "default",
        },
        said("user", prompt),
        said("assistant", "Reading it."),
        tool("started"),
        tool("completed"),
        said("assistant", f"echo: {prompt}"),
    ]
    result = {
        "type": "result",
        "subtype": "success",
        "is_error": False,
        "duration_ms": 9,
        "duration_api_ms": 9,
        "result": f"echo: {prompt}",
        "session_id": chat,
        "request_id": "r1",
    }
    if "changed-chat" in words:
        result["session_id"] = str(uuid.uuid4())
    if "failed-result" in words:
        result |= {"subtype": "error", "is_error": True}
    if "no-result" not in words:
        events.append(result)
    return events


def main() -> int:
    argv = sys.argv[1:]
    env = {name: os.environ.get(name) for name in WATCHED}
    if argv[:1] in (["models"], ["status"]):
        log({"program": "cursor-agent", "probe": argv, "env": env})
        if argv == ["status"]:
            print("✓ Logged in")
            return 0
        out, err, code = MODELS[os.environ.get("STANDIN_AUTH", "in")]
        sys.stdout.write(out)
        sys.stderr.write(err)
        return code
    prompt = sys.stdin.read().strip()
    words = prompt.split()
    workspace = flag(argv, "--workspace") or os.getcwd()
    chat = flag(argv, "--resume") or str(uuid.uuid4())
    entry: dict[str, Any] = {"program": "cursor-agent", "argv": argv, "stdin": prompt}
    entry |= {"pid": os.getpid(), "cwd": os.getcwd(), "env": env, "chat": chat}
    if "auth-fail" in words:
        log(entry)
        sys.stderr.write(TURN_SIGNED_OUT)
        return 1
    folder = chat_dir(workspace, chat)
    if "--resume" not in argv:
        folder.mkdir(parents=True, exist_ok=True)
        (folder / "store.db").touch()
    # A resumed chat is opened as it is: nothing is made for it.
    try:
        with (folder / "store.db").open("r+") as handle:
            handle.seek(0, os.SEEK_END)
            handle.write(prompt + "\n")
    except OSError as error:
        log(entry | {"store": error.strerror})
        sys.stderr.write(f"Error: chat {chat} could not be opened\n")
        return 1
    if "writes" in words:
        entry["probes"] = probes(folder)
    log(entry)
    for word in words:
        if word.startswith("sleep:"):
            time.sleep(float(word.split(":", 1)[1]))
    for event in stream(chat, prompt, words):
        emit(event)
    return 0


if __name__ == "__main__":
    sys.exit(main())
