"""Mistral Vibe records its sessions through owned `[[hooks]]` elements
(A1c): the callbacks of two live headless turns on Vibe 3.1.5, replayed through
the real binary with a temporary `VIBE_HOME` holding the captured session
store, file one turn per committed turn with each executed tool's output and
the committed answer, never a candidate a later hook may reject."""

from __future__ import annotations

import json
import os
import subprocess
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import pytest

from tests.contract import vibe_payloads as vibe
from tests.contract.profile_support import bind, install
from tests.contract.support import Binary
from tests.contract.test_profile_capture import capture_profile

pytestmark = pytest.mark.skipif(os.name == "nt", reason="POSIX paths and links")
GAP = "neosian: this Vibe turn is not recorded"


@dataclass(frozen=True)
class Machine:
    binary: Binary

    @property
    def vibe_home(self) -> Path:
        return self.binary.directory / "vibe home"

    @property
    def work(self) -> Path:
        return self.binary.directory / "work"

    @property
    def root(self) -> Path:
        return self.binary.home

    def environment(self) -> dict[str, str]:
        return {**self.binary.environment(), "VIBE_HOME": str(self.vibe_home)}

    def hook(
        self, event: str, index: int = 0, *extra: str, **changes: Any
    ) -> subprocess.CompletedProcess[str]:
        """One callback, run as Vibe runs it: in the session's folder."""
        argv = ["record", "--agent", "vibe", *extra]
        if "--profile" not in extra:
            argv += ["--root", str(self.root), "--spool", str(self.root / "spool")]
        text = vibe.payload(event, self.vibe_home, self.work, index, **changes)
        return subprocess.run(
            [str(self.binary.executable), *argv],
            input=text,
            cwd=self.work,
            env=self.environment(),
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )

    def run(self, *events: tuple[Any, ...]) -> str:
        """Callbacks in order, each `(event, index, changes...)`; all stderr."""
        said = []
        for event, index, *changes in events:
            done = self.hook(event, index, **(changes[0] if changes else {}))
            assert done.returncode == 0, done.stderr
            assert done.stdout == "" or event == "session_start", done.stdout
            said.append(done.stderr)
        return "".join(said)

    def turns(self, native: str = vibe.NATIVE) -> list[dict[str, Any]]:
        path = self.root / "conversations" / native / "turns.jsonl"
        if not path.exists():
            return []
        return [json.loads(line) for line in path.read_text().splitlines()]

    def stored(self) -> bytes:
        return b"".join(p.read_bytes() for p in self.root.rglob("*") if p.is_file())


@pytest.fixture
def machine(binary: Binary) -> Machine:
    found = Machine(binary)
    found.work.mkdir()
    found.vibe_home.mkdir()
    return found


def messages(turn: dict[str, Any]) -> list[tuple[str, Any]]:
    return [
        (m["role"], m["content"] or [c["name"] for c in m["tool_calls"]])
        for m in turn["messages"]
    ]


TURN_1 = (
    ("pre_agent", 0),
    ("post_tool", 0),
    ("post_agent", 0),
    ("notification", 0),
    ("session_end", 0),
)
TURN_2 = (("pre_agent", 1), ("post_agent", 1), ("notification", 1))


def test_a_committed_turn_is_recorded_once_and_read_back(machine: Machine) -> None:
    vibe.session(machine.vibe_home, "after-turn-1")
    start = machine.hook("session_start")
    assert start.returncode == 0, start.stderr
    context = json.loads(start.stdout)["hook_specific_output"]["additional_context"]
    assert context.startswith("[neosian memory")
    stderr = machine.run(*TURN_1, ("notification", 0), ("pre_agent", 0))
    assert GAP not in stderr
    [turn] = machine.turns()
    output = vibe.OUTPUT.replace("$WORK", str(machine.work))
    assert messages(turn) == [
        ("user", vibe.PROMPT_1),
        ("assistant", ["file_system.read_file"]),
        ("tool", output),
        ("assistant", vibe.ANSWER_1),
    ]
    assert turn["actor"] == f"vibe:{vibe.NATIVE}"
    recall = machine.binary.run(
        "recall", vibe.NATIVE, "1", "--call", vibe.CALL, "--root", str(machine.root)
    )
    assert recall.returncode == 0 and "banana split" in recall.stdout, recall.stderr


def test_the_resumed_turn_records_only_itself(machine: Machine) -> None:
    vibe.session(machine.vibe_home, "during-turn-2")
    machine.run(("session_start", 1), *TURN_2)
    [turn] = machine.turns()
    assert messages(turn) == [("user", vibe.PROMPT_2), ("assistant", vibe.ANSWER_2)]
    assert vibe.PROMPT_1.encode() not in machine.stored()


def test_a_lost_notification_is_recovered_at_the_next_prompt(machine: Machine) -> None:
    vibe.session(machine.vibe_home, "during-turn-2")
    machine.run(("pre_agent", 0), ("post_tool", 0), ("post_agent", 0))
    assert machine.turns() == []
    machine.run(*TURN_2)
    assert [messages(t)[-1] for t in machine.turns()] == [
        ("assistant", vibe.ANSWER_1),
        ("assistant", vibe.ANSWER_2),
    ]


def test_a_rejected_candidate_and_its_retry_record_the_committed_answer_once(
    machine: Machine,
) -> None:
    vibe.session(machine.vibe_home, "during-turn-2")
    rejected = {"response_text": "WRONG FIRST TRY"}
    machine.run(
        ("pre_agent", 1),
        ("post_agent", 1, rejected),
        ("post_agent", 1),
        ("notification", 1),
    )
    [turn] = machine.turns()
    assert messages(turn)[-1] == ("assistant", vibe.ANSWER_2)
    assert b"WRONG FIRST TRY" not in machine.stored()


def test_a_turn_never_shown_committed_records_nothing(machine: Machine) -> None:
    # The checkpoint names turn one; turn two's commit is not in the journal.
    vibe.session(machine.vibe_home, "uncommitted")
    stderr = machine.run(*TURN_2, ("session_end", 1))
    assert machine.turns() == [] and GAP not in stderr
    assert vibe.ANSWER_1.encode() not in machine.stored()
    later = machine.run(("pre_agent", 0, {"turn_id": "turn-later"}))
    assert f"{GAP}: the earlier turn was never shown committed" in later
    assert machine.turns() == []


def test_a_failed_tool_call_is_recorded_with_its_error(machine: Machine) -> None:
    vibe.session(machine.vibe_home, "after-turn-1")
    failed = {"tool_status": "failure", "tool_output": None, "tool_output_text": None}
    failed["tool_error"] = "No such file: note.txt"
    machine.run(
        ("pre_agent", 0),
        ("post_tool", 0, failed),
        ("post_agent", 0),
        ("notification", 0),
    )
    [turn] = machine.turns()
    assert ("tool", "error: No such file: note.txt") in messages(turn)


def test_a_subagent_is_never_recorded_as_its_own_session(machine: Machine) -> None:
    child = "9f1c0a77-1111-4222-8333-444455556666"
    vibe.session(machine.vibe_home, "after-turn-1", native=child)
    nested = {"session_id": child, "parent_session_id": vibe.NATIVE}
    path = {"transcript_path": f"{machine.vibe_home}/logs/session/unified/{child}"}
    machine.run(*((event, index, {**nested, **path}) for event, index in TURN_1))
    assert machine.turns(child) == [] and machine.turns() == []
    assert not list((machine.root / "spool").glob(f"{child}*"))


@pytest.mark.parametrize("place", ["foreign", "symlink", "missing"])
def test_only_this_sessions_own_directory_is_read(machine: Machine, place: str) -> None:
    unified = machine.vibe_home / "logs" / "session" / "unified"
    changes: dict[str, Any] = {}
    if place == "foreign":
        elsewhere = vibe.session(
            machine.binary.directory / "other home", "after-turn-1"
        )
        changes["transcript_path"] = str(elsewhere)
    elif place == "symlink":
        elsewhere = vibe.session(
            machine.binary.directory / "other home", "after-turn-1"
        )
        unified.mkdir(parents=True)
        (unified / vibe.NATIVE).symlink_to(elsewhere)
    stderr = machine.run(*((event, index, changes) for event, index in TURN_1))
    assert GAP in stderr
    assert machine.turns() == [] and vibe.ANSWER_1.encode() not in machine.stored()


@pytest.mark.parametrize("mode", ["off", "paused"])
def test_capture_off_and_pause_read_no_session(machine: Machine, mode: str) -> None:
    binary = machine.binary
    install(binary, capture_profile("off" if mode == "off" else "local"))
    bind(binary, "--root", str(binary.directory / "knowledge"))
    history = binary.directory / "history"
    bind(binary, "--root", str(history), "--capture", "local", source="history")
    # Were the session read, this link would be reported as a gap.
    elsewhere = vibe.session(binary.directory / "other home", "after-turn-1")
    unified = machine.vibe_home / "logs" / "session" / "unified"
    unified.mkdir(parents=True)
    (unified / vibe.NATIVE).symlink_to(elsewhere)
    profile = ("--profile", "portable", "--json")
    first = machine.hook("pre_agent", 0, *profile)
    assert first.returncode == 0, first.stderr
    if mode == "paused":
        conversation = json.loads(first.stdout)["session_id"]
        paused = binary.json("record", "pause", conversation)
        assert paused["disposition"] == "capture_paused"
    events = ("post_tool", "post_agent", "notification", "session_end")
    runs = [machine.hook(event, 0, *profile) for event in events]
    expected = "capture_off" if mode == "off" else "capture_paused"
    for run in runs:
        assert run.returncode == 0, run.stderr
        assert json.loads(run.stdout)["disposition"].startswith(expected)
    assert GAP not in "".join(r.stderr for r in [first, *runs])
    assert not list((binary.home / "profile-spool").glob("*.vibe"))


MINE = '# my hooks\n[[hooks]]\nname = "lint"  # keep\ntype = "post_agent"\ncommand = "make check"\n'
NAMES = [
    f"neosian-{kind}"
    for kind in (
        "session_start",
        "pre_agent",
        "post_tool",
        "post_agent",
        "notification",
        "session_end",
    )
]


def setup(
    machine: Machine, level: str, *extra: str
) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [
            str(machine.binary.executable),
            "setup",
            "--client",
            "vibe",
            "--level",
            level,
            *extra,
        ],
        cwd=machine.work,
        env=machine.environment(),
        capture_output=True,
        text=True,
        timeout=60,
        check=False,
    )


def hooks_file(machine: Machine, level: str) -> Path:
    if level == "user":
        return machine.vibe_home / "hooks.toml"
    return machine.work / ".vibe" / "hooks.toml"


def hooks(path: Path) -> dict[str, dict[str, Any]]:
    import tomllib

    return {h["name"]: h for h in tomllib.loads(path.read_text())["hooks"]}


@pytest.mark.parametrize("level", ["user", "project"])
def test_the_hook_elements_install_beside_other_hooks_and_refresh(
    machine: Machine, level: str
) -> None:
    path = hooks_file(machine, level)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(MINE)
    preview = setup(machine, level)
    assert preview.returncode == 0, preview.stderr
    assert path.read_text() == MINE
    first = setup(machine, level, "--write", "--json")
    assert first.returncode == 0, first.stdout + first.stderr
    text = path.read_text()
    assert text.startswith(MINE + '\n[[hooks]]\nname = "neosian-session_start"\n')
    found = hooks(path)
    assert list(found) == ["lint", *NAMES]
    assert found["neosian-pre_agent"]["match"] == "main"
    assert found["neosian-post_agent"]["match"] == "main"
    assert found["neosian-notification"]["match"] == "re:turn_completed|turn_failed"
    assert all("strict" not in found[name] for name in NAMES)
    command = found["neosian-post_tool"]["command"]
    assert " record " in command and "--agent vibe" in command
    assert setup(machine, level, "--write").returncode == 0
    assert path.read_text() == text
    status = subprocess.run(
        [str(machine.binary.executable), "status", "--json"],
        cwd=machine.work,
        env=machine.environment(),
        capture_output=True,
        text=True,
        check=True,
    )
    [row] = [c for c in json.loads(status.stdout)["clients"] if c["client"] == "vibe"]
    assert row["hooks_present"] is True and "recording" not in row
    if level == "user":
        # The refresh restores an element it lacks, as a new element at the end.
        lacking = text.replace(
            '\n[[hooks]]\nname = "neosian-session_end"\ntype = "session_end"\n'
            f'command = "{command}"\n',
            "",
        )
        assert lacking != text
        path.write_text(lacking)
        report = subprocess.run(
            [str(machine.binary.executable), "setup", "--refresh", "--json"],
            cwd=machine.work,
            env=machine.environment(),
            capture_output=True,
            text=True,
            check=True,
        )
        [vibe_row] = [
            c for c in json.loads(report.stdout)["clients"] if c["client"] == "vibe"
        ]
        assert vibe_row["result"] == "updated"
        assert path.read_text() == text


def test_a_user_install_removes_only_our_project_elements(machine: Machine) -> None:
    project = hooks_file(machine, "project")
    project.parent.mkdir(parents=True)
    project.write_text(MINE)
    assert setup(machine, "project", "--write").returncode == 0
    user = setup(machine, "user", "--write", "--json")
    assert user.returncode == 0, user.stdout
    assert json.loads(user.stdout)["clients"][0]["hooks"]["displaced"] == str(project)
    assert project.read_text() == MINE
    refused = setup(machine, "project", "--write")
    assert refused.returncode == 1 and "both would record" in refused.stdout


@pytest.mark.parametrize(
    "text,reason",
    [
        (
            MINE
            + '\n[[hooks]]\nname = "neosian-pre_agent"\ntype = "pre_agent"\ncommand = "./mine.sh"\n',
            "taken by another",
        ),
        (
            MINE
            + '\n[[hooks]]\nname = "mine"\ntype = "pre_agent"\ncommand = "neosian record --agent vibe"\n',
            "both would record",
        ),
        ("[[hooks]\n", "does not parse as TOML"),
        ('hooks = [{ name = "lint", type = "post_agent", command = "x" }]\n', "form"),
    ],
)
def test_a_hooks_file_neosian_cannot_own_is_refused_with_nothing_written(
    machine: Machine, text: str, reason: str
) -> None:
    path = hooks_file(machine, "user")
    path.write_text(text)
    result = setup(machine, "user", "--write", "--json")
    assert result.returncode == 1
    assert reason in json.loads(result.stdout)["clients"][0]["hooks"]["error"]
    assert sorted(p.name for p in machine.vibe_home.iterdir()) == ["hooks.toml"]
    assert path.read_text() == text


def test_the_mcp_instructions_follow_the_hooked_clients(machine: Machine) -> None:
    """Vibe's startup context reached the model through `session_start` in a live
    3.1.5 canary, so its server instructions carry the discipline alone, as for
    the other hooked clients; Antigravity's keep the startup blocks."""
    initialize = {
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "contract", "version": "0"},
        },
    }

    def instructions(actor: str) -> str:
        served = subprocess.run(
            [str(machine.binary.executable), "mcp", "--root", str(machine.root)]
            + ["--actor", actor],
            input=json.dumps(initialize) + "\n",
            cwd=machine.work,
            env=machine.environment(),
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )
        answer = json.loads(served.stdout.splitlines()[0])
        return str(answer["result"]["instructions"])

    hooked = instructions("mcp:claude-code")
    assert instructions("mcp:vibe") == hooked
    assert instructions("mcp:agy") != hooked and "The index below" not in hooked
    assert "The index below" in instructions("mcp:agy")


def test_a_long_prior_journal_is_read_back_only_to_the_turn(machine: Machine) -> None:
    """32 MiB of earlier records, past the 16 MiB bound: only the window from
    the turn's own reservation is read, so the turn still closes."""
    directory = vibe.session(machine.vibe_home, "during-turn-2")
    journal = directory / "journal" / "0000000000000036.jsonl"
    record = {"type": "projection_delta", "payload": {"delta": [], "pad": "p" * 8192}}
    earlier = "".join(json.dumps({**record, "sequence": n}) + "\n" for n in range(4096))
    journal.write_text(earlier + journal.read_text())
    assert GAP not in machine.run(*TURN_2)
    [turn] = machine.turns()
    assert messages(turn) == [("user", vibe.PROMPT_2), ("assistant", vibe.ANSWER_2)]
