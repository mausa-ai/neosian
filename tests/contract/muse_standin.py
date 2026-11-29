"""A stand-in for Muse Code 1.4.25's headless command (X6b): `muse exec
--json --prompt-file /dev/stdin --session-id ID ...` and `muse usage
--json`. Like Muse it refuses a standard input that is not a regular file.
It logs its argv, its prompt, what kind of file its stdin was, the private
configuration it found and the variables a child must or must not hold to
the test's collector, keeps the session under `$XDG_DATA_HOME/muse/sessions/
YYYY/MM/DD/ID/` as Muse does (today's local date for a new session, the
existing directory of that ID when there is one), and replays the literal lines of live runs
(`fixtures/harness/muse-read-turn.jsonl` from record/investigation-2026-11-29/
streams/muse-readonly.jsonl, and `muse-bad-model.jsonl`), changing only the
stream ID, the prompt and the final text, or dropping whole lines.

Words in the prompt choose a behavior: the read turn is the default;
`failed` (the captured failed run, exit 1, or exit 0 with `zero`),
`no-terminal`, `changed-session`
(the terminal names another session), `no-key` (the captured missing
credentials, exit 1), `sleep:N`, `writes` (benign writes to $STANDIN_WRITES,
`$SESSION_DIR` expanded), `probe` (or `probe-write`, which also tries a
memory write: start the registered MCP server as Muse would and list its
tools). $STANDIN_AUTH chooses the `usage` answer: `in` or
`out`.
"""

from __future__ import annotations

import errno
import json
import os
import socket
import stat
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

WATCHED = (
    "NEOSIAN_HARNESS_CHILD",
    "NEOSIAN_HARNESS_SESSION",
    "NEOSIAN_HARNESS_PARENT",
    "NEOSIAN_CLIENT_TOKEN",
    "NEOSIAN_SERVE_TOKEN",
    "MUSE_NO_AUTO_UPDATE",
    "XDG_CONFIG_HOME",
)


def log(entry: dict[str, Any]) -> None:
    host, port = os.environ["STANDIN_LOG"].rsplit(":", 1)
    line = {"dir": os.environ["STANDIN_DIR"], "entry": entry}
    with socket.create_connection((host, int(port)), timeout=10) as connection:
        connection.sendall((json.dumps(line) + "\n").encode())
        connection.makefile("rb").readline()


def flag(argv: list[str], name: str) -> str | None:
    return argv[argv.index(name) + 1] if name in argv else None


def config() -> dict[str, Any]:
    """What the child's configuration home holds of Muse's: the settings'
    keys and every field of the sign-in record's providers, or False."""
    base = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config") / "muse"
    settings = base / "settings.json"
    found = json.loads(settings.read_text()) if settings.is_file() else {}
    auth: Any = False
    if (base / "auth.json").is_file():
        providers = json.loads((base / "auth.json").read_text())["providers"]
        auth = sorted({field for provider in providers.values() for field in provider})
    return {"settings": sorted(found), "auth": auth, "mcp": found.get("mcpServers", {})}


MINIMAL_ENV = ("HOME", "LOGNAME", "PATH", "SHELL", "TERM", "USER")


def serve(entry: dict[str, Any], cwd: str, write: bool) -> dict[str, Any]:
    """Start the registered server as the client would, with the client's
    minimal environment and the entry's own, list its tools, and with
    `write` try to create a memory document: the tool names and the write's
    answer."""
    env = {k: os.environ[k] for k in MINIMAL_ENV if k in os.environ}
    env |= entry.get("env", {})
    calls = (
        [
            {
                "name": "memory",
                "arguments": {
                    "command": "create",
                    "path": "/user/from-child.md",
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
    argv = [command] if isinstance(command, str) else list(command)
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
    found: dict[str, Any] = {"tools": tools}
    if write:
        result = answers.get(3, {}).get("result", {})
        found["write"] = {
            "isError": result.get("isError"),
            "text": (result.get("content") or [{}])[0].get("text", ""),
        }
    return found


def writes(session_dir: Path) -> dict[str, str]:
    results = {}
    for name, path in json.loads(os.environ.get("STANDIN_WRITES", "{}")).items():
        try:
            Path(path.replace("$SESSION_DIR", str(session_dir))).write_text("x\n")
            results[name] = "written"
        except OSError as error:
            results[name] = errno.errorcode.get(error.errno or 0, "error")
    return results


def stream(name: str, session: str, prompt: str) -> list[dict[str, Any]]:
    path = Path(os.environ["STANDIN_FIXTURES"]) / name
    lines = [json.loads(line) for line in path.read_text().splitlines()]
    for line in lines:
        line["stream"]["id"] = session
        payload = line["payload"]
        if line["payload_type"] == "turn.input.user":
            payload["prompt"] = prompt
        if line["payload_type"] in ("run.output.delta", "run.terminal.completed"):
            payload["text"] = f"echo: {prompt}"
    return lines


def main() -> int:
    argv = sys.argv[1:]
    env = {name: os.environ.get(name) for name in WATCHED}
    if argv[:1] == ["usage"]:
        log({"program": "muse", "probe": argv, "env": env, "config": config()})
        if os.environ.get("STANDIN_AUTH", "in") == "out":
            sys.stderr.write("muse usage: not logged in: run `muse login` first\n")
            return 1
        print(
            '{"schemaVersion":1,"allowance":null,"reason":"no_allowance","hint":null}'
        )
        return 0
    held = os.fstat(0)
    entry: dict[str, Any] = {"program": "muse", "argv": argv, "env": env}
    entry |= {"stdin_regular": stat.S_ISREG(held.st_mode), "stdin_links": held.st_nlink}
    entry |= {"pid": os.getpid(), "config": config()}
    if not stat.S_ISREG(held.st_mode):
        log(entry)
        sys.stderr.write("--prompt-file /dev/stdin is not a regular file\n")
        return 1
    prompt = sys.stdin.read()
    entry["prompt"] = prompt
    words = prompt.split()
    if "no-key" in words:
        log(entry)
        sys.stderr.write(
            "missing meta credentials: run `muse login` or set META_API_KEY, or save "
            f"credentials at {os.environ.get('XDG_CONFIG_HOME')}/muse/auth.json\n"
        )
        return 1
    session = flag(argv, "--session-id") or ""
    data = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share")
    sessions = data / "muse" / "sessions"
    found = sorted(sessions.glob(f"*/*/*/{session}"))
    day = time.strftime("%Y/%m/%d", time.localtime())
    session_dir = found[0] if found else sessions / day / session
    session_dir.mkdir(parents=True, exist_ok=True)
    entry["sessions"] = [str(p.relative_to(sessions)) for p in found]
    with (session_dir / "session.jsonl").open("a") as handle:
        handle.write(json.dumps({"prompt": prompt}) + "\n")
    if "writes" in words:
        entry["writes"] = writes(session_dir)
    servers = list(entry["config"]["mcp"].values())
    if servers and ("probe" in words or "probe-write" in words):
        entry["served"] = serve(servers[0], os.getcwd(), "probe-write" in words)
    log(entry | {"session": session})
    for word in words:
        if word.startswith("sleep:"):
            time.sleep(float(word.split(":", 1)[1]))
    name = "muse-bad-model.jsonl" if "failed" in words else "muse-read-turn.jsonl"
    lines = stream(name, session, prompt)
    if "no-terminal" in words:
        lines = [x for x in lines if not x["payload_type"].startswith("run.terminal")]
    if "changed-session" in words:
        lines[-1]["stream"]["id"] = "01a22601-18c9-7eb1-bb12-c182e2fb1bc5"
    for line in lines:
        sys.stdout.write(json.dumps(line) + "\n")
        sys.stdout.flush()
    return 1 if "failed" in words and "zero" not in words else 0


if __name__ == "__main__":
    sys.exit(main())
