"""A stand-in for Cursor CLI 2026.11.22-e9042b2's headless command (X5b,
X7a): `cursor-agent -p --output-format stream-json ...` with the prompt on
stdin, `cursor-agent models` and `cursor-agent status`. It logs its argv,
its stdin and the variables a child must or must not hold to the test's
collector, writes its chat store where Cursor would, and replays the
literal lines of a live run (`fixtures/harness/cursor-read-turn.jsonl`,
from record/x7a-2026-11-29/probe/cursor-direct-readonly.jsonl, scrubbed,
without the MCP lookup a child never has), changing only the chat ID, the
prompt, the final text and the directory, or dropping or changing whole
lines. Like Cursor, it starts its local worker's socket in the workspace's
worker directory, and before resuming a chat it takes the chat's claim lock
under /tmp/cursor-agent-persist-<uid>; either refused ends it with exit 1,
as Cursor does (seen live). A failure goes to stderr with exit 1. Captured:
the in-turn and `models` sign-in failures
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

import contextlib
import errno
import hashlib
import json
import os
import re
import socket
import sqlite3
import sys
import time
import uuid
from pathlib import Path
from typing import Any

WATCHED = (
    "TMPDIR",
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


def history(store: Path, prompt: str) -> tuple[list[str], str | None]:
    """The chat's earlier prompts, and this one kept, as Cursor keeps a chat:
    in SQLite, whose rollback journal `store.db-journal` is made beside the
    store (X7d). A write the policy refuses fails soft, as Cursor's does:
    the turn goes on, and a later resume finds nothing of it."""
    earlier: list[str] = []
    try:
        con = sqlite3.connect(store)
        with contextlib.suppress(sqlite3.OperationalError):
            earlier = [row[0] for row in con.execute("select prompt from turns")]
        con.execute("create table if not exists turns (prompt text)")
        con.execute("insert into turns values (?)", (prompt,))
        con.commit()
        con.close()
    except sqlite3.Error as error:
        return earlier, str(error)
    return earlier, None


def stream(
    chat: str, prompt: str, words: list[str], earlier: list[str] | None = None
) -> list[dict[str, Any]]:
    path = Path(os.environ["STANDIN_FIXTURES"]) / "cursor-read-turn.jsonl"
    text = path.read_text().replace("/workspace", os.getcwd())
    events = [json.loads(line) for line in text.splitlines()]
    for event in events:
        event["session_id"] = chat
        if event["type"] == "user":
            event["message"]["content"][0]["text"] = prompt
        if event["type"] == "assistant":
            event["message"]["content"][0]["text"] = f"echo: {prompt}"
    result = events[-1]
    result["result"] = f"echo: {prompt}"
    if earlier is not None:
        # A resumed turn answers from what the chat kept.
        result["result"] += f" (after: {' | '.join(earlier) or 'nothing'})"
    if "changed-chat" in words:
        result["session_id"] = str(uuid.uuid4())
    if "failed-result" in words:
        result |= {"subtype": "error", "is_error": True}
    if "no-result" in words:
        events.pop()
    return events


def worker(workspace: str) -> socket.socket:
    """The local worker's socket, as Cursor 2026.11.22 makes it (paths.js):
    `<slug>` below the first of `<data>/projects`, `<data>`, `$TMPDIR/.cursor`
    of at most 83 characters, else `/tmp/.cursor`; shortened with a hash
    past 91 characters. Lengths are measured as neosian's policy measures
    them (X7c Y7): bytes of the canonical path."""
    data = os.environ.get("CURSOR_DATA_DIR", "").strip() or str(Path.home() / ".cursor")
    data = os.path.realpath(data)
    tmp = os.path.realpath(os.environ.get("TMPDIR") or "/tmp")
    bases = [os.path.join(data, "projects"), data, os.path.join(tmp, ".cursor")]
    base = next((b for b in bases if len(b.encode()) <= 83), "/tmp/.cursor")
    slug = re.sub("-+", "-", re.sub("[^a-zA-Z0-9]", "-", workspace)).strip("-")
    whole = os.path.join(base, slug)
    if len(whole) > 91:
        whole = f"{whole[:83]}-{hashlib.sha256(whole.encode()).hexdigest()[:7]}"
    os.makedirs(whole, exist_ok=True)
    held = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    held.bind(os.path.join(whole, "worker.sock"))
    return held


def claim(chat: str) -> None:
    """The claim lock Cursor takes before resuming a chat, then drops."""
    root = Path(f"/tmp/cursor-agent-persist-{os.getuid()}")
    for place in (root, root / "claim-locks", root / "bindings"):
        place.mkdir(mode=0o700, exist_ok=True)
    lock = root / "claim-locks" / f"{chat.lower()}.lock"
    lock.mkdir(mode=0o700)
    (lock / "owner.json").write_text(json.dumps({"version": 1, "pid": os.getpid()}))
    (lock / "owner.json").unlink()
    lock.rmdir()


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
    try:
        held = worker(workspace)
        entry["worker_socket"] = held.getsockname()
        if "--resume" in argv:
            claim(chat)
    except OSError as error:
        log(entry | {"worker": error.strerror})
        sys.stderr.write(f"Error: EPERM: {error.strerror}\n")
        return 1
    folder = chat_dir(workspace, chat)
    if "--resume" not in argv:
        folder.mkdir(parents=True, exist_ok=True)
        (folder / "store.db").touch()
    # A resumed chat is opened as it is: nothing is made for it.
    try:
        with (folder / "store.db").open("r+"):
            pass
    except OSError as error:
        log(entry | {"store": error.strerror})
        sys.stderr.write(f"Error: chat {chat} could not be opened\n")
        return 1
    earlier, refused = history(folder / "store.db", prompt)
    entry |= {"history": earlier, "store_error": refused}
    if "writes" in words:
        entry["probes"] = probes(folder)
    log(entry)
    for word in words:
        if word.startswith("sleep:"):
            time.sleep(float(word.split(":", 1)[1]))
    resumed = earlier if "--resume" in argv else None
    for event in stream(chat, prompt, words, resumed):
        emit(event)
    name = held.getsockname()
    held.close()
    os.unlink(name)
    # Unlike Cursor, which keeps them, leave nothing outside the test.
    with contextlib.suppress(OSError):
        os.rmdir(os.path.dirname(name))
    return 0


if __name__ == "__main__":
    sys.exit(main())
