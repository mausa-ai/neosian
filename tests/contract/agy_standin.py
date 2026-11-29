"""A stand-in for Antigravity CLI 1.5.20's headless command (X6a): `agy
--input-format stream-json --output-format stream-json ...` reading one
`user` line on stdin, and `agy models`. It logs its argv, its stdin and the
variables a child must or must not hold to the test's collector, keeps its
conversation in `~/.gemini/antigravity-cli/conversations/` as agy does, and
replays the literal lines of live runs (`fixtures/harness/agy-read-turn.jsonl`
from record/investigation-2026-11-29/streams/agy-stdin-turn1.jsonl,
`agy-bad-model.jsonl`, `agy-models-signed-in.txt`), changing only the
conversation ID and the final answer, or adding or dropping whole lines.

Words in the prompt choose a behavior: the read turn is the default;
`no-result` (no result line), `changed-conversation` (the result names
another conversation), `bad-model` (the captured failure result, exit 1,
or exit 0 with `zero`), `sleep:N`, `writes` (benign writes and reads of
$STANDIN_WRITES and $STANDIN_READS, `$CONVERSATION` expanded to a new
conversation's file and `$OWN` to the turn's own). $STANDIN_AUTH chooses the
`models` answer: `in` or `out` (the captured signed-out answer).
"""

from __future__ import annotations

import errno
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
    "NEOSIAN_SERVE_TOKEN",
    "AGY_CLI_DISABLE_AUTO_UPDATE",
)
SIGNED_OUT = (
    "Fetching available models...\n"
    "Error: Please sign in to view available models. "
    "Launch the CLI without arguments to sign in.\n"
)


def log(entry: dict[str, Any]) -> None:
    host, port = os.environ["STANDIN_LOG"].rsplit(":", 1)
    line = {"dir": os.environ["STANDIN_DIR"], "entry": entry}
    with socket.create_connection((host, int(port)), timeout=10) as connection:
        connection.sendall((json.dumps(line) + "\n").encode())
        connection.makefile("rb").readline()


def flag(argv: list[str], name: str) -> str | None:
    return argv[argv.index(name) + 1] if name in argv else None


def fixtures() -> Path:
    return Path(os.environ["STANDIN_FIXTURES"])


def probes(conversation: Path, own: Path) -> dict[str, str]:
    results = {}
    for name, path in json.loads(os.environ.get("STANDIN_WRITES", "{}")).items():
        path = path.replace("$CONVERSATION", str(conversation))
        try:
            with Path(path.replace("$OWN", str(own))).open("a") as handle:
                handle.write("x\n")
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


def stream(conversation: str, prompt: str, words: list[str]) -> list[dict[str, Any]]:
    path = fixtures() / "agy-read-turn.jsonl"
    lines = [json.loads(line) for line in path.read_text().splitlines()]
    for line in lines:
        body = line.get(line["event"]) if line["event"] != "init" else line
        assert isinstance(body, dict)
        body["conversation_id"] = conversation
    lines[-1]["result"]["response"] = f"echo: {prompt}\n"
    if "changed-conversation" in words:
        lines[-1]["result"]["conversation_id"] = str(uuid.uuid4())
    if "no-result" in words:
        lines = lines[:-1]
    return lines


def main() -> int:
    argv = sys.argv[1:]
    env = {name: os.environ.get(name) for name in WATCHED}
    if argv[:1] == ["models"]:
        log({"program": "agy", "probe": argv, "env": env})
        if os.environ.get("STANDIN_AUTH", "in") == "out":
            sys.stderr.write(SIGNED_OUT)
            return 1
        sys.stderr.write("Fetching available models...\n")
        sys.stdout.write((fixtures() / "agy-models-signed-in.txt").read_text())
        return 0
    raw = sys.stdin.read()
    message = json.loads(raw)
    prompt = message["message"]["content"]
    words = prompt.split()
    entry: dict[str, Any] = {"program": "agy", "argv": argv, "stdin": raw}
    entry |= {"pid": os.getpid(), "cwd": os.getcwd(), "env": env}
    if "bad-model" in words:
        log(entry)
        sys.stdout.write((fixtures() / "agy-bad-model.jsonl").read_text())
        sys.stderr.write("error: invalid model selection\n")
        return 0 if "zero" in words else 1
    conversation = flag(argv, "--conversation") or str(uuid.uuid4())
    store = Path.home() / ".gemini" / "antigravity-cli" / "conversations"
    database = store / f"{conversation}.db"
    if "--conversation" in argv and not database.is_file():
        log(entry | {"resumed": False})
        sys.stderr.write(f"error: conversation {conversation} not found\n")
        return 1
    with database.open("a") as handle:
        handle.write(prompt + "\n")
    if "writes" in words:
        entry["probes"] = probes(store / f"{uuid.uuid4()}.db", database)
    log(entry | {"conversation": conversation})
    for word in words:
        if word.startswith("sleep:"):
            time.sleep(float(word.split(":", 1)[1]))
    for line in stream(conversation, prompt, words):
        sys.stdout.write(json.dumps(line) + "\n")
        sys.stdout.flush()
    return 0


if __name__ == "__main__":
    sys.exit(main())
