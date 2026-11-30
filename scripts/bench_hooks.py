"""Latency gate: p50 of 20 warm binary runs, spawn included, over a 50 MB home.

Budgets: version 5 ms; prompt/tool 10 ms; stop/start/MCP initialize 50 ms.
A supplied --home is copied, never changed. The default seed is literal data.

The hook events are measured again on three more copies of the home (DESIGN
section 40.54 item 17; plan section C, rulings D12 and E13 of the T1e1 plan),
under the same budgets: with a pending queue of 50 conversations of four
1 MiB turns for a URL no hook here serves, every conversation lock held by
the bench so each lander a hook starts exits at once, every append scanning
it against the default keep limit, then with fresh session-start notices
and with the notice lock held; with `[record] keep_bytes` written out,
and once at the limit,
so every append deletes a turn; and on a home that keeps records, where a
Stop never lands inline, then with a sizable session landed there as records
(24 turns of two 200 KB tool results), which session start reads as light
records. Every lander a hook starts is stopped by the bench.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import time
from collections.abc import Callable, Iterator
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, contextmanager, suppress
from pathlib import Path
from typing import Final

ROOT: Final = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from tests.contract.replay import harness  # noqa: E402
from tests.contract.replay.corpus import MOUNTS, RECORD, SESSION  # noqa: E402

PROJECT_NAME = "demo"
from tests.contract import (  # noqa: E402
    agy_payloads as agy,
    vibe_payloads as vibe,
)
from tests.contract.replay.payloads import (  # noqa: E402
    prompt,
    session_start,
    stop,
    tool,
)

RUNS: Final = 20
WARMUP: Final = 3
# event -> (argv, payload, budget in ms); None payload is a bare verb.
EVENTS: Final = (
    ("version", ("version",), None, 5.0),
    ("UserPromptSubmit", RECORD, prompt("bench", session=SESSION), 10.0),
    ("PostToolUse", RECORD, tool(session=SESSION), 10.0),
    ("Stop", RECORD, stop("bench", session=SESSION), 50.0),
    ("SessionStart", RECORD, session_start("startup", session=SESSION), 50.0),
    ("initialize", ("mcp", *MOUNTS), None, 50.0),
)
# The queue cases: conversations, turns each, a turn's bytes; the design's
# 512 MiB default (item 23) as the limit every append scans against.
QUEUE: Final = (50, 4, 1_048_576)
FULL_KEEP: Final = 536_870_912
UNSERVED: Final = "http://127.0.0.1:9"
# The records session: its id, turns, tool rounds a turn, a result's bytes.
RECORDS_SESSION: Final = ("4a5b6c7d-0000-4000-8000-00000000000a", 24, 2, 200_000)
SLOTS: Final = ("slot-1.lock", "slot-2.lock")
_INITIALIZE: Final = {
    "jsonrpc": "2.0",
    "id": 1,
    "method": "initialize",
    "params": {
        "protocolVersion": "2025-06-18",
        "capabilities": {},
        "clientInfo": {"name": "bench", "version": "0"},
    },
}


def _one_shot(argv: list[str], stdin: bytes | None, space: harness.Workspace) -> float:
    started = time.perf_counter()
    subprocess.run(
        argv,
        input=stdin,
        capture_output=True,
        env=space.environment(),
        cwd=space.project,
        check=True,
        timeout=30,
    )
    return (time.perf_counter() - started) * 1000


def _initialize(argv: list[str], space: harness.Workspace) -> float:
    started = time.perf_counter()
    server = subprocess.Popen(
        argv,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        env=space.environment(),
        cwd=space.project,
    )
    assert server.stdin is not None and server.stdout is not None
    try:
        server.stdin.write((json.dumps(_INITIALIZE) + "\n").encode())
        server.stdin.flush()
        with ThreadPoolExecutor(max_workers=1) as reader:
            response = reader.submit(server.stdout.readline)
            try:
                line = response.result(timeout=30)
            finally:
                elapsed = (time.perf_counter() - started) * 1000
                server.kill()
            assert json.loads(line)["result"]["serverInfo"]["name"] == "neosian"
        return elapsed
    finally:
        if server.poll() is None:
            server.kill()
        server.wait(timeout=5)


def _measure(
    executable: Path,
    event: str,
    argv: tuple[str, ...],
    payload: dict[str, object] | None,
    space: harness.Workspace,
    prepare: Callable[[], None] | None = None,
) -> float:
    full = [str(executable), *(space.expand(a) for a in argv)]
    stdin = None if payload is None else space.expand(json.dumps(payload)).encode()

    def once() -> float:
        if prepare is not None:  # unmeasured
            prepare()
        if event == "initialize":
            return _initialize(full, space)
        if (
            event == "Stop"
        ):  # a real landing: a prompt and a tool round first, unmeasured
            for before in (prompt("bench", session=SESSION), tool(session=SESSION)):
                _one_shot(full, space.expand(json.dumps(before)).encode(), space)
        return _one_shot(full, stdin, space)

    for _ in range(WARMUP):
        once()
    return statistics.median(once() for _ in range(RUNS))


@contextmanager
def _home(args: argparse.Namespace) -> Iterator[tuple[Path, str, str]]:
    """The reference home: a copy of the maintainer's, or a seeded one."""
    with tempfile.TemporaryDirectory() as scratch:
        base = Path(scratch)
        source = ROOT / "tests/contract/replay/home"
        metadata = json.loads((source.parent / "seed.json").read_text())
        seeded = base / "seed"
        shutil.copytree(Path(args.home).expanduser() if args.home else source, seeded)
        user, proj = metadata["user"], metadata["proj"]
        if not args.home:
            # Literal records, independent of a product implementation: 50 MB
            # across 50 conversations, four 250 KB turns each.
            for n in range(50):
                directory = seeded / "conversations" / f"bench-{n:03d}"
                directory.mkdir(parents=True)
                turns = [
                    {
                        "neosian_format": 1,
                        "turn": turn,
                        "created_at": "2026-01-01T00:00:00Z",
                        "actor": "cli:bench",
                        "messages": [
                            {"role": "user", "content": "bench " + "x" * 250_000}
                        ],
                    }
                    for turn in range(1, 5)
                ]
                (directory / "turns.jsonl").write_text(
                    "".join(json.dumps(row) + "\n" for row in turns)
                )
        yield seeded, user, proj


def _turn_text(size: int, nonce: int) -> str:
    """A closed turn of `size` bytes: its opening line, a prompt, a stop."""
    opening = json.dumps(
        {
            "kind": "span",
            "opened_at": "2026-01-01T00:00:00.000000Z",
            "nonce": f"00000000-0000-4000-8000-{nonce:012d}",
        }
    )
    stop = json.dumps({"kind": "stop", "text": "done"})
    head = f'{opening}\n{{"kind": "prompt", "text": "'
    tail = f'"}}\n{stop}\n'
    return head + "x" * (size - len(head) - len(tail)) + tail


def _plant_turn(
    home: Path, conversation: str, n: int, closed_at: str, size: int
) -> None:
    """A pending turn and its state, for `UNSERVED`, as a Stop closes one."""
    directory = home / "spool" / "pending" / conversation
    directory.mkdir(parents=True, exist_ok=True)
    text = _turn_text(size, n)
    state = {
        "draft": "p" + f"{n:032x}",
        "next_seq": 0,
        "fingerprint": None,
        "destination": {
            "kind": "remote",
            "url": UNSERVED,
            "credential_sha256": "0" * 64,
        },
        "attempt": 0,
        "closed_at": closed_at,
        "bytes": len(text.encode()),
        "agent": "claude-code",
        "actor": f"claude-code:{conversation}",
        "session": conversation,
        "conversation_id": conversation,
        "scope": "user:bench",
        "mount": "user",
        "provenance": None,
        "parent": None,
        "project": "/bench",
    }
    (directory / f"{n}.state").write_text(json.dumps(state))
    (directory / f"{n}.jsonl").write_text(text)


def _plant_queue(home: Path) -> list[str]:
    """The pending queue; the conversations sort before the bench's own."""
    conversations, turns, size = QUEUE
    names = [f"0bench-{c:03d}" for c in range(conversations)]
    for c, name in enumerate(names):
        for n in range(1, turns + 1):
            _plant_turn(home, name, n, f"2026-01-01T00:{c:02d}:{n:02d}.000000Z", size)
    return names


def _kept_bytes(home: Path) -> int:
    """What the keep limit counts: every `.jsonl` of the home's spool trees."""
    total = 0
    for tree in (home / "spool", home / "profile-spool"):
        for pattern in ("*.jsonl", "pending/*/*.jsonl", "held/*/*.jsonl"):
            total += sum(file.stat().st_size for file in tree.glob(pattern))
    return total


def _keep(home: Path, keep: int | None) -> None:
    config = home / "config.toml"
    if keep is None:
        config.unlink(missing_ok=True)
    else:
        config.write_text(f"[record]\nkeep_bytes = {keep}\n")


@contextmanager
def _held(files: list[Path]) -> Iterator[None]:
    """Each file locked with `flock`, as the binary's `try_lock` takes it."""
    import fcntl

    with ExitStack() as stack:
        for file in files:
            file.parent.mkdir(parents=True, exist_ok=True)
            if not file.exists():
                file.write_bytes(b"\0")
            handle = stack.enter_context(file.open("rb"))
            fcntl.flock(handle, fcntl.LOCK_EX)
        yield


def _locks(home: Path, conversations: list[str]) -> list[Path]:
    return [home / "spool" / "pending" / c / ".lock" for c in conversations]


def _slots(home: Path) -> list[Path]:
    return [home / "spool" / "landing" / name for name in SLOTS]


def _landers(home: Path) -> set[int]:
    """The `record-land` processes started for `home`, from the process table.
    `-ww` asks for whole command lines: `ps` otherwise cuts a row to COLUMNS,
    which some Python builds set to 80 for their children."""
    table = subprocess.run(
        ["ps", "-A", "-ww", "-o", "pid=", "-o", "args="],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    # The home as a whole argument: another home sharing its prefix is not it.
    lander = re.compile(rf"record-land --home {re.escape(str(home))}(\s|$)")
    return {
        int(line.split(None, 1)[0])
        for line in table.splitlines()
        if lander.search(line)
    }


def _stop_landers(home: Path) -> int:
    """Kills every lander the bench's hooks started for `home`; how many."""
    stopped: set[int] = set()
    deadline = time.monotonic() + 10
    while running := _landers(home):
        for pid in running:
            with suppress(ProcessLookupError):
                os.kill(pid, signal.SIGKILL)
            stopped.add(pid)
        if time.monotonic() > deadline:
            raise RuntimeError(f"landers still running: {sorted(running)}")
        time.sleep(0.05)
    return len(stopped)


def _row(label: str, ms: float, budget: float) -> bool:
    """Prints one case; whether it is over its budget."""
    verdict = "ok" if ms <= budget else "OVER BUDGET"
    print(f"{label:<40}{ms:10.1f}{budget:10.1f}  {verdict}")
    return verdict != "ok"


def _hook(event: str) -> tuple[dict[str, object] | None, float]:
    """The payload and budget of a hook event of `EVENTS`."""
    for name, _, payload, budget in EVENTS:
        if name == event:
            return payload, budget
    raise KeyError(event)


def _case(
    rust: Path,
    space: harness.Workspace,
    label: str,
    event: str,
    prepare: Callable[[], None] | None = None,
) -> bool:
    payload, budget = _hook(event)
    return _row(label, _measure(rust, event, RECORD, payload, space, prepare), budget)


def _notice_cases(rust: Path, space: harness.Workspace, home: Path) -> bool:
    """SessionStart with fresh notices over the queue: its destination
    blocked and its turns unserved, what was told forgotten before each
    run, so each run claims and writes; then with the notice lock held by
    the bench, so each run finds it taken. The record goes afterwards."""
    landing = home / "spool" / "landing"
    landing.mkdir(parents=True, exist_ok=True)
    descriptor = {"kind": "remote", "url": UNSERVED, "credential_sha256": "0" * 64}
    compact = json.dumps(descriptor, separators=(",", ":")).encode()
    record = landing / f"{hashlib.sha256(compact).hexdigest()[:32]}.json"
    block = {
        "reason": "storage",
        "status": 413,
        "code": "storage_exceeded",
        "message": "full",
        "since": "2026-01-01T00:00:00.000000Z",
        "next_attempt": "2099-01-01T00:00:00.000000Z",
    }
    fields = {"wait_until": None, "failing_since": None, "cause": "full"}
    record.write_text(json.dumps({"host": "127.0.0.1:9", "block": block, **fields}))
    told = landing / "notices.ack"

    def forget() -> None:
        told.unlink(missing_ok=True)

    print("notices: the queue's destination blocked, every run tells it afresh")
    over = _case(rust, space, "SessionStart, fresh notices", "SessionStart", forget)
    with _held([landing / "notices.lock"]):
        label = "SessionStart, notice lock held"
        over |= _case(rust, space, label, "SessionStart", forget)
    assert not told.exists(), "a start that found the lock taken told nothing"
    record.unlink()
    return over


def _queue_cases(rust: Path, seeded: Path, user: str, proj: str) -> tuple[bool, Path]:
    """The pending queue with `keep_bytes` unset, then set (D12)."""
    space = harness.workspace(
        seeded,
        seeded.parent / "queue",
        user=user,
        proj=proj,
        session="",
        project_name=PROJECT_NAME,
    )
    home = space.home
    names = _plant_queue(home)
    conversations, turns, size = QUEUE
    over = False
    try:
        with _held(_locks(home, [*names, SESSION])):
            megabytes = _kept_bytes(home) / 1e6
            print(
                f"pending queue: {conversations} conversations x {turns} turns "
                f"({megabytes:.1f} MB), every lock held, keep_bytes unset (512 MiB)"
            )
            over |= _case(rust, space, "Stop, slots free (spawn)", "Stop")
            with _held(_slots(home)):
                over |= _case(rust, space, "Stop, both slots held", "Stop")
            over |= _case(rust, space, "UserPromptSubmit (spawn)", "UserPromptSubmit")
            over |= _case(rust, space, "PostToolUse", "PostToolUse")
            over |= _case(
                rust, space, "SessionStart (state scan, spawn)", "SessionStart"
            )
            over |= _notice_cases(rust, space, home)
            _keep(home, FULL_KEEP)
            print(f"full queue: the same, keep_bytes = {FULL_KEEP}, every append scans")
            over |= _case(
                rust, space, "UserPromptSubmit (scan, spawn)", "UserPromptSubmit"
            )
            over |= _case(rust, space, "PostToolUse (scan)", "PostToolUse")
            over |= _case(rust, space, "Stop (scan, spawn)", "Stop")
            # At the limit: an older turn of an unlocked conversation is
            # planted before each run, and that run deletes and counts it.
            _keep(home, _kept_bytes(home) + size // 2)

            def older() -> None:
                closed = "2025-01-01T00:00:00.000000Z"
                _plant_turn(home, "0bench-old", 1, closed, size)

            over |= _case(
                rust,
                space,
                "PostToolUse at the limit (deletes one)",
                "PostToolUse",
                older,
            )
            drops = json.loads((home / "spool/landing/drops.json").read_text())
            assert drops["turns"] == WARMUP + RUNS, drops
            assert drops["bytes"] == (WARMUP + RUNS) * size, drops
    finally:
        print(f"landers stopped: {_stop_landers(home)}")
    return over, home


def _records_session(rust: Path, space: harness.Workspace) -> None:
    """A sizable session closed by the real hooks with both landing slots
    held, then landed as records by `neosian record-land` in the foreground."""
    session, turns, rounds, size = RECORDS_SESSION
    full = [str(rust), *(space.expand(a) for a in RECORD)]
    line = "make: built target {n} of the bench, nothing to report\n"
    output = "".join(line.format(n=n) for n in range(size // len(line)))
    with _held(_slots(space.home)):
        for n in range(turns):
            events = [prompt(f"step {n}", session=session)]
            events += [
                tool(
                    "Bash",
                    tool_input={"command": f"make {n}-{r}"},
                    response=output,
                    tool_use_id=f"toolu_{n}_{r}",
                    session=session,
                )
                for r in range(rounds)
            ]
            events.append(stop(f"done {n}", session=session))
            for event in events:
                _one_shot(full, space.expand(json.dumps(event)).encode(), space)
    land = [str(rust), "record-land", "--home", str(space.home)]
    landed = subprocess.run(
        land, env=space.environment(), capture_output=True, check=True, timeout=600
    )
    assert json.loads(landed.stdout)["landed"] >= turns, landed.stdout
    begin = space.expand(json.dumps(session_start("startup", session=SESSION)))
    started = subprocess.run(
        full,
        input=begin.encode(),
        capture_output=True,
        env=space.environment(),
        cwd=space.project,
        check=True,
        timeout=30,
    )
    assert f"USER: step {turns - 1}".encode() in started.stdout, started.stdout[-4096:]


# Antigravity's argv as setup writes it (no --project: the payload names it).
AGY_RECORD: Final = (
    "record",
    "--root",
    "{home}",
    "--spool",
    "{spool}",
    "--agent",
    "agy",
)
# A prior history of the session past the transcript cap: steps of 8 KB.
AGY_PRIOR: Final = (4096, 8192)


def _agy_payload(event: str, first: int, index: int = 0) -> dict[str, object]:
    """A captured agy 1.5.15 callback for the turn starting at step `first`."""
    numbers = (
        {"initialNumSteps": first + 1 + 3 * index} if "Invocation" in event else {}
    )
    call = {"stepIdx": first + 3} if "Tool" in event else {}
    body: dict[str, object] = json.loads(
        agy.payload(event, Path("{project}"), index, **numbers, **call)
    )
    return body


def _agy_transcript(space: harness.Workspace, prior: bool) -> int:
    """The session's transcript under the workspace's HOME; the turn's first step."""
    count, size = AGY_PRIOR if prior else (0, 0)
    steps = [agy.step(n, "MODEL", "GENERIC", content="o" * size) for n in range(count)]
    turn = agy.turn(count, agy.PROMPT, agy.OUTPUT, agy.ANSWER)
    agy.write(space.home.parent, steps + turn)
    return count


def _agy_cases(rust: Path, space: harness.Workspace) -> bool:
    """agy's callbacks with the captured payloads: each measured run starts a
    fresh generation, the callbacks before it unmeasured; the Stop again over
    a prior history past the transcript cap, read back from the end."""
    full = [str(rust), *(space.expand(a) for a in AGY_RECORD)]
    over = False
    for prior in (False, True):
        first = _agy_transcript(space, prior)
        before = {
            "PreInvocation": [],
            "PostToolUse": [_agy_payload("PreInvocation", first)],
            "Stop": [
                _agy_payload("PreInvocation", first),
                _agy_payload("PostToolUse", first),
                _agy_payload("PreInvocation", first, 1),
            ],
            "SessionStart": [],
        }
        budgets = {
            "PreInvocation": 10.0,
            "PostToolUse": 10.0,
            "Stop": 50.0,
            "SessionStart": 50.0,
        }
        events = ["Stop"] if prior else list(budgets)
        for event in events:

            def fresh(
                event: str = event, before: dict[str, list[dict[str, object]]] = before
            ) -> None:
                for name in (f"{agy.NATIVE}.agy", f"{agy.NATIVE}.jsonl"):
                    (space.spool / name).unlink(missing_ok=True)
                for payload in before[event]:
                    _one_shot(full, space.expand(json.dumps(payload)).encode(), space)

            label = f"agy {event}" + (
                f", {(first * AGY_PRIOR[1]) >> 20} MiB prior" if prior else ""
            )
            ms = _measure(
                rust, label, AGY_RECORD, _agy_payload(event, first), space, fresh
            )
            over |= _row(label, ms, budgets[event])
    return over


VIBE_RECORD: Final = (
    "record",
    "--root",
    "{home}",
    "--spool",
    "{spool}",
    "--agent",
    "vibe",
)
# A prior journal of the session past the journal cap: records of 8 KB.
VIBE_PRIOR: Final = (4096, 8192)


def _vibe_payload(event: str, home: Path, index: int = 0) -> dict[str, object]:
    """A captured Vibe 3.1.5 callback, the session under `home`/.vibe."""
    body: dict[str, object] = json.loads(
        vibe.payload(event, home / ".vibe", Path("{project}"), index)
    )
    return body


def _vibe_session(space: harness.Workspace, prior: bool) -> None:
    """The captured session under the workspace's HOME: between the turns,
    or during turn two with a long journal before it."""
    vibe_home = space.home.parent / ".vibe"
    shutil.rmtree(vibe_home, ignore_errors=True)
    directory = vibe.session(vibe_home, "during-turn-2" if prior else "after-turn-1")
    if prior:
        count, size = VIBE_PRIOR
        journal = directory / "journal" / "0000000000000036.jsonl"
        earlier = "".join(
            json.dumps(
                {
                    "type": "projection_delta",
                    "sequence": n,
                    "payload": {"delta": [], "pad": "p" * size},
                }
            )
            + "\n"
            for n in range(count)
        )
        journal.write_text(earlier + journal.read_text())


def _vibe_cases(rust: Path, space: harness.Workspace) -> bool:
    """Vibe's callbacks with the captured payloads: each measured run starts a
    fresh turn, the callbacks before it unmeasured; the commit check again
    over a journal past its cap, read back from the end to the turn."""
    full = [str(rust), *(space.expand(a) for a in VIBE_RECORD)]
    home = space.home.parent
    over = False
    for prior in (False, True):
        _vibe_session(space, prior)
        turn = 1 if prior else 0
        before: dict[str, list[dict[str, object]]] = {
            "pre_agent": [],
            "post_tool": [_vibe_payload("pre_agent", home, turn)],
            "notification": [
                _vibe_payload("pre_agent", home, turn),
                _vibe_payload("post_tool", home),
                _vibe_payload("post_agent", home, turn),
            ],
            "session_start": [],
        }
        budgets = {
            "pre_agent": 10.0,
            "post_tool": 10.0,
            "notification": 50.0,
            "session_start": 50.0,
        }
        for event in ["notification"] if prior else list(budgets):

            def fresh(
                event: str = event, before: dict[str, list[dict[str, object]]] = before
            ) -> None:
                for name in (f"{vibe.NATIVE}.vibe", f"{vibe.NATIVE}.jsonl"):
                    (space.spool / name).unlink(missing_ok=True)
                for payload in before[event]:
                    _one_shot(full, space.expand(json.dumps(payload)).encode(), space)

            size = (VIBE_PRIOR[0] * VIBE_PRIOR[1]) >> 20
            label = f"vibe {event}" + (
                f" (commit), {size} MiB prior journal" if prior else ""
            )
            payload = _vibe_payload(event, home, turn)
            ms = _measure(rust, label, VIBE_RECORD, payload, space, fresh)
            over |= _row(label, ms, budgets[event])
    return over


def _records_cases(rust: Path, seeded: Path, user: str, proj: str) -> tuple[bool, Path]:
    """A home that keeps records: a Stop starts a lander (ruling E13)."""
    space = harness.workspace(
        seeded,
        seeded.parent / "records",
        user=user,
        proj=proj,
        session="",
        project_name=PROJECT_NAME,
    )
    enable = [str(rust), "records", "enable", "--root", str(space.home), "--json"]
    subprocess.run(enable, env=space.environment(), capture_output=True, check=True)
    print("records home: the same home after `neosian records enable`")
    over = False
    try:
        for event in ("UserPromptSubmit", "PostToolUse", "Stop", "SessionStart"):
            over |= _case(rust, space, event, event)
        _records_session(rust, space)
        label = "SessionStart, a sizable records session"
        over |= _case(rust, space, label, "SessionStart")
    finally:
        print(f"landers stopped: {_stop_landers(space.home)}")
    return over, space.home


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument(
        "--home", help="a home to copy and measure against (never written)"
    )
    parser.add_argument(
        "--seed", action="store_true", help="seed a home of the reference shape instead"
    )
    parser.add_argument(
        "--binary",
        type=Path,
        help=f"the Rust binary (default: ${harness.BINARY_ENV}, else target/)",
    )
    args = parser.parse_args(argv)
    if bool(args.home) == args.seed:
        parser.error("one of --home DIR or --seed")
    rust = args.binary or harness.rust_door()
    if rust is None:
        parser.error("no binary: `cargo build --release` or --binary PATH")
    rust = rust.resolve()
    doors: dict[str, Path] = {"rust": rust}
    verbs = harness.binary_verbs(rust)
    failed = False
    with _home(args) as (seeded, user, proj):
        spaces = {
            door: harness.workspace(
                seeded,
                seeded.parent / door,
                user=user,
                proj=proj,
                session="",  # the gate's cases name no session
                project_name=PROJECT_NAME,
            )
            for door in doors
        }
        print(
            f"{'case':<40}{'rust':>10}{'budget':>10}  verdict  (p50 of {RUNS} warm runs, ms, spawn included)"
        )
        print("plain home")
        for event, argv_, payload, budget in EVENTS:
            if argv_[0] in verbs:
                rust_ms = _measure(doors["rust"], event, argv_, payload, spaces["rust"])
                failed |= _row(event, rust_ms, budget)
            else:
                raise RuntimeError(f"required benchmark verb missing: {argv_[0]}")
        print("Antigravity CLI (captured 1.5.15 payloads, a literal transcript)")
        failed |= _agy_cases(rust, spaces["rust"])
        print("Mistral Vibe (captured 3.1.5 payloads and session store)")
        failed |= _vibe_cases(rust, spaces["rust"])
        homes = [spaces["rust"].home]
        print(f"landers stopped: {_stop_landers(homes[0])}")
        for group in (_queue_cases, _records_cases):
            over, home = group(rust, seeded, user, proj)
            failed |= over
            homes.append(home)
        left = sum(len(_landers(home)) for home in homes)
        print(f"landers left running: {left}")
        failed |= left != 0
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
