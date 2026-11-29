"""A stand-in for Mistral Vibe 3.1.5's headless command (X6a): `vibe -p
--output streaming --workdir D ...` with the prompt on stdin. It logs its
argv, its stdin and the variables a child must or must not hold to the
test's collector, keeps its session in `$VIBE_HOME` as Vibe does, and
replays the literal lines of a live run (`fixtures/harness/vibe-read-turn.jsonl`,
from record/investigation-2026-11-29/streams/vibe-stdin-turn1.jsonl without
its hook notices; `vibe-denied-effect.json`, a denied write of the live
read-only run), changing only the session and turn IDs, the prompt and the
final answer, or adding or dropping whole lines.

Words in the prompt choose a behavior: the read turn is the default;
`denied` (a denied write before the answer), `no-commit` (the stream ends
on the tool call), `changed-session` (the answer names another session),
`unknown-model` and `no-key` (Vibe's captured failures, exit 1),
`garbled` (a plain-text line after the answer, exit 0), `hold` (a process
of its own session holds its output open past the answer for 2 seconds).
It logs what its home held when it started and the MCP servers its
configuration registers; `probe` (or `probe-write`, which also tries a
memory write) starts the registered server as Vibe would and lists its
tools. Like Vibe, it pins its
plugins in its home's plugin store (a manifest, a blob, the session's
plugin data), refuses to resume a session whose pins are gone ("pinned
plugin environment could not be rebuilt", exit 2, seen live), and leaves a
read-only unpacked plugin package there.
`sleep:N`, `writes` (benign writes to $STANDIN_WRITES, `$VIBE_HOME`
expanded).
"""

from __future__ import annotations

import errno
import json
import os
import shlex
import socket
import subprocess
import sys
import time
import tomllib
import uuid
from pathlib import Path
from typing import Any

WATCHED = (
    "NEOSIAN_HARNESS_CHILD",
    "NEOSIAN_HARNESS_SESSION",
    "NEOSIAN_HARNESS_PARENT",
    "NEOSIAN_CLIENT_TOKEN",
    "NEOSIAN_SERVE_TOKEN",
    "VIBE_HOME",
    "VIBE_ENABLE_MCP",
    "VIBE_ENABLE_AUTO_UPDATE",
    "VIBE_ENABLE_UPDATE_CHECKS",
)
KEYCHAIN = (
    "Reading API keys from the macOS Keychain "
    "(set them as environment variables to skip this)\n"
)
FAILURES = {
    "unknown-model": "Error: Unknown model: no-such-alias-xyz. Available: "
    "deepseek-v4-1-flash-1017, mistral-large-4-0, mistral-medium-latest\n",
    "no-key": "Error: Missing MISTRAL_API_KEY environment variable for mistral "
    "provider\n",
}


def log(entry: dict[str, Any]) -> None:
    host, port = os.environ["STANDIN_LOG"].rsplit(":", 1)
    line = {"dir": os.environ["STANDIN_DIR"], "entry": entry}
    with socket.create_connection((host, int(port)), timeout=10) as connection:
        connection.sendall((json.dumps(line) + "\n").encode())
        connection.makefile("rb").readline()


def flag(argv: list[str], name: str) -> str | None:
    return argv[argv.index(name) + 1] if name in argv else None


def writes(home: str) -> dict[str, str]:
    results = {}
    for name, path in json.loads(os.environ.get("STANDIN_WRITES", "{}")).items():
        try:
            Path(path.replace("$VIBE_HOME", home)).write_text("probe\n")
            results[name] = "written"
        except OSError as error:
            results[name] = errno.errorcode.get(error.errno or 0, "error")
    return results


MINIMAL_ENV = ("HOME", "LOGNAME", "PATH", "SHELL", "TERM", "USER")


def serve(entry: dict[str, Any], cwd: str, write: str | None) -> dict[str, Any]:
    """Start the registered server as the client would (a string command
    split as Vibe splits it, with `shlex`), with the client's minimal
    environment and the entry's own, list its tools, and with `write` try
    to create that memory document by name, whatever the client allows:
    the tool names, the write's answer and the server's stderr."""
    env = {k: os.environ[k] for k in MINIMAL_ENV if k in os.environ}
    env |= entry.get("env", {})
    calls = (
        [
            {
                "name": "memory",
                "arguments": {
                    "command": "create",
                    "path": write,
                    "file_text": "from a child\n",
                },
            }
        ]
        if write
        else []
    )
    lines = [
        {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
        {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
    ] + [
        {"jsonrpc": "2.0", "id": 3 + n, "method": "tools/call", "params": call}
        for n, call in enumerate(calls)
    ]
    command = entry["command"]
    argv = shlex.split(command) if isinstance(command, str) else list(command)
    done = subprocess.run(
        [*argv, *entry.get("args", [])],
        input="".join(json.dumps(line) + "\n" for line in lines),
        capture_output=True,
        text=True,
        env=env,
        cwd=cwd,
        timeout=30,
        check=False,
    )
    answers = {a.get("id"): a for a in map(json.loads, done.stdout.splitlines())}
    tools = sorted(
        t["name"] for t in answers.get(2, {}).get("result", {}).get("tools", [])
    )
    found: dict[str, Any] = {"tools": tools, "stderr": done.stderr[-2000:]}
    if write:
        result = answers.get(3, {}).get("result", {})
        found["write"] = {
            "isError": result.get("isError"),
            "text": (result.get("content") or [{}])[0].get("text", ""),
        }
    return found


def fixture(name: str) -> list[dict[str, Any]]:
    path = Path(os.environ["STANDIN_FIXTURES"]) / name
    return [json.loads(line) for line in path.read_text().splitlines()]


def stream(session: str, prompt: str, words: list[str]) -> list[dict[str, Any]]:
    turn = f"turn-{uuid.uuid4().hex}"
    lines = fixture("vibe-read-turn.jsonl")
    if "denied" in words:
        lines.insert(3, fixture("vibe-denied-effect.json")[0])
    for line in lines:
        line["sessionId"] = session
        line["turnId"] = turn
    lines[0]["content"][0]["text"] = prompt
    lines[-1]["content"][0]["text"] = f"echo: {prompt}"
    if "no-commit" in words:
        lines = lines[:3]
    if "changed-session" in words:
        lines[-1]["sessionId"] = str(uuid.uuid4())
    return lines


def main() -> int:
    argv = sys.argv[1:]
    env = {name: os.environ.get(name) for name in WATCHED}
    prompt = sys.stdin.read().strip()
    words = prompt.split()
    entry: dict[str, Any] = {"program": "vibe", "argv": argv, "stdin": prompt}
    entry |= {"pid": os.getpid(), "cwd": os.getcwd(), "env": env}
    sys.stderr.write(KEYCHAIN)
    for word, said in FAILURES.items():
        if word in words:
            log(entry)
            sys.stderr.write(said)
            return 1
    home = os.environ["VIBE_HOME"]
    entry["home"] = sorted(
        str(p.relative_to(home)) for p in Path(home).rglob("*") if not p.is_dir()
    )
    config = Path(home) / "config.toml"
    servers = (
        tomllib.loads(config.read_text()).get("mcp_servers", [])
        if config.is_file()
        else []
    )
    entry["mcp"] = servers
    entry["tool_permissions"] = (
        tomllib.loads(config.read_text()).get("tools", {}) if config.is_file() else {}
    )
    # `probe` lists the server's tools; `probe-write` also writes
    # /user/from-child.md, `write-at:<path>` that path.
    at = [word.split(":", 1)[1] for word in words if word.startswith("write-at:")]
    write = at[0] if at else ("/user/from-child.md" if "probe-write" in words else None)
    if servers and ("probe" in words or write):
        entry["served"] = serve(servers[0], os.getcwd(), write)
    session = flag(argv, "--resume") or str(uuid.uuid4())
    journal = Path(home) / "logs" / "session" / "unified" / session
    if "--resume" in argv and not journal.is_dir():
        log(entry | {"resumed": False})
        sys.stderr.write(f"Error: No session {session}\n")
        return 1
    store = Path(home) / "logs" / "session" / "plugins"
    pins = [store / "manifests" / "e4.json", store / "blobs" / "e4"]
    pins.append(store / "data" / session / "vibe" / "state.json")
    if "--resume" in argv and not all(pin.is_file() for pin in pins):
        log(entry | {"resumed": False})
        sys.stderr.write(
            "Error: The session's pinned plugin environment could not be rebuilt\n"
        )
        return 2
    for pin in pins:
        pin.parent.mkdir(parents=True, exist_ok=True)
        pin.write_text("pinned\n")
    journal.mkdir(parents=True, exist_ok=True)
    # Vibe unpacks its bundled plugins read-only into its home (seen live).
    package = store / "packages" / "e4"
    if not package.exists():
        (package / "skills").mkdir(parents=True)
        (package / "skills" / "SKILL.md").write_text("skill\n")
        for place in (package / "skills", package):
            place.chmod(0o555)
    with (journal / "turns.jsonl").open("a") as handle:
        handle.write(json.dumps({"prompt": prompt}) + "\n")
    if "writes" in words:
        entry["writes"] = writes(home)
    log(entry | {"session": session})
    for word in words:
        if word.startswith("sleep:"):
            time.sleep(float(word.split(":", 1)[1]))
    for line in stream(session, prompt, words):
        sys.stdout.write(json.dumps(line) + "\n")
        sys.stdout.flush()
    if "garbled" in words:
        sys.stdout.write("Error: the provider went away\n")
    if "hold" in words:
        import subprocess

        sleep = "/bin/sleep"
        subprocess.Popen([sleep, "2"], stdout=sys.stdout, start_new_session=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
