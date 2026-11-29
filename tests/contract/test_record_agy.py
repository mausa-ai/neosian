"""Antigravity CLI records its sessions through one owned hook group (A1b):
the captured callbacks of agy 1.5.15, replayed through the real binary in a
temporary home holding a literal transcript, file one turn per completed
generation with the tool's real output and the final answer, read only from
this session's own transcript window, and nothing for any turn that does not
verify."""

from __future__ import annotations

import json
import os
import subprocess
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import pytest

from tests.contract import agy_payloads as agy
from tests.contract.profile_support import bind, install
from tests.contract.support import Binary
from tests.contract.test_profile_capture import capture_profile

pytestmark = pytest.mark.skipif(os.name == "nt", reason="POSIX paths and links")
GAP = "neosian: this Antigravity turn is not recorded"


@dataclass(frozen=True)
class Machine:
    binary: Binary

    @property
    def home(self) -> Path:
        return self.binary.directory

    @property
    def work(self) -> Path:
        return self.home / "work" / "agy"

    @property
    def root(self) -> Path:
        return self.binary.home

    def hook(
        self, event: str, index: int = 0, *extra: str, **changes: Any
    ) -> subprocess.CompletedProcess[str]:
        """One callback, run as agy runs it: in its configuration directory."""
        config = self.home / ".gemini" / "config"
        config.mkdir(parents=True, exist_ok=True)
        argv = ["record", "--agent", "agy", *extra]
        if "--profile" not in extra:
            argv += ["--root", str(self.root), "--spool", str(self.root / "spool")]
        return subprocess.run(
            [str(self.binary.executable), *argv],
            input=agy.payload(event, self.work, index, **changes),
            cwd=config,
            env=self.binary.environment(),
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )

    def turn_once(
        self, prompt: str = agy.PROMPT, first: int = 0, system: bool = True, **stop: Any
    ) -> str:
        """The callbacks of one turn with one tool round (as `agy.turn` lays
        it out from step `first`); the stderr of all of them."""
        steps = 1 + first
        call = {"stepIdx": first + (3 if system else 2)}
        said = {"lastUserInput": prompt}
        runs = [
            self.hook("PreInvocation", 0, initialNumSteps=steps, **said),
            self.hook("PreToolUse", 0, **call, **said),
            self.hook("PostToolUse", 0, **call, **said),
            self.hook("PostInvocation", 0, initialNumSteps=steps, **said),
            self.hook("PreInvocation", 1, initialNumSteps=steps + 3, **said),
            self.hook("Stop", 0, **said, **stop),
        ]
        for run in runs:
            assert run.returncode == 0, run.stderr
            assert json.loads(run.stdout) == {}
        return "".join(run.stderr for run in runs)

    def turns(self) -> list[dict[str, Any]]:
        path = self.root / "conversations" / agy.NATIVE / "turns.jsonl"
        if not path.exists():
            return []
        return [json.loads(line) for line in path.read_text().splitlines()]

    def stored(self) -> bytes:
        return b"".join(p.read_bytes() for p in self.root.rglob("*") if p.is_file())


@pytest.fixture
def machine(binary: Binary) -> Machine:
    found = Machine(binary)
    found.work.mkdir(parents=True)
    return found


def messages(turn: dict[str, Any]) -> list[tuple[str, Any]]:
    return [
        (m["role"], m["content"] or [c["name"] for c in m["tool_calls"]])
        for m in turn["messages"]
    ]


def test_a_completed_turn_is_recorded_once_and_read_back(machine: Machine) -> None:
    agy.write(machine.home, agy.turn(0, agy.PROMPT, agy.OUTPUT, agy.ANSWER))
    start = machine.hook("SessionStart")
    assert start.returncode == 0, start.stderr
    [step] = json.loads(start.stdout)["injectSteps"]
    assert step["systemMessage"]["systemMessage"].startswith("[neosian memory")
    for event in ("PreInvocation", "PreInvocation", "PreToolUse"):
        assert json.loads(machine.hook(event).stdout) == {}
    for event in ("PostToolUse", "PostToolUse", "PostInvocation"):
        assert json.loads(machine.hook(event).stdout) == {}
    machine.hook("PreInvocation", 1)
    for _ in range(2):
        stop = machine.hook("Stop")
        assert stop.returncode == 0 and GAP not in stop.stderr, stop.stderr
    [turn] = machine.turns()
    assert messages(turn) == [
        ("user", agy.PROMPT),
        ("assistant", ["read_file"]),
        ("tool", agy.OUTPUT),
        ("assistant", agy.ANSWER),
    ]
    assert turn["actor"] == f"agy:{agy.NATIVE}"
    recall = machine.binary.run(
        "recall", agy.NATIVE, "1", "--call", agy.CALL, "--root", str(machine.root)
    )
    assert recall.returncode == 0, recall.stderr
    assert "1: banana split" in recall.stdout
    status = subprocess.run(
        [str(machine.binary.executable), "status", "--json"],
        cwd=machine.work,
        env=machine.binary.environment(),
        capture_output=True,
        text=True,
        check=True,
    )
    assert json.loads(status.stdout)["last_session"]["agent"] == "agy"


def test_each_generation_is_one_turn_and_a_resumed_one_records_alone(
    machine: Machine,
) -> None:
    second = agy.turn(5, agy.PROMPT, "1: cherry", "cherry", system=False)
    agy.write(machine.home, agy.turn(0, "earlier", "1: apple", "OLD ANSWER") + second)
    # Only the resumed generation's callbacks: turn one ran before neosian.
    machine.turn_once(first=5, system=False)
    [turn] = machine.turns()
    assert messages(turn)[2:] == [("tool", "1: cherry"), ("assistant", "cherry")]
    assert b"OLD ANSWER" not in machine.stored() and b"apple" not in machine.stored()
    # The same text in a later generation is a new turn.
    third = agy.turn(9, agy.PROMPT, "1: plum", "plum", system=False)
    agy.write(machine.home, agy.turn(0, "earlier", "1: a", "OLD") + second + third)
    machine.turn_once(first=9, system=False)
    assert [messages(t)[-1] for t in machine.turns()] == [
        ("assistant", "cherry"),
        ("assistant", "plum"),
    ]


def test_an_old_answer_is_never_taken_for_this_turn(machine: Machine) -> None:
    unanswered = agy.turn(5, agy.PROMPT, agy.OUTPUT, "", system=False)
    agy.write(machine.home, agy.turn(0, "earlier", "x", "OLD ANSWER") + unanswered)
    stderr = machine.turn_once(first=5, system=False)
    assert f"{GAP}: the turn does not end with a completed answer" in stderr
    assert machine.turns() == [] and b"OLD ANSWER" not in machine.stored()


@pytest.mark.parametrize("place", ["foreign", "symlink", "hardlink", "missing"])
def test_only_this_sessions_own_transcript_is_read(
    machine: Machine, place: str
) -> None:
    steps = agy.turn(0, agy.PROMPT, agy.OUTPUT, agy.ANSWER)
    elsewhere = machine.home / "elsewhere" / "transcript_full.jsonl"
    elsewhere.parent.mkdir()
    elsewhere.write_text("".join(json.dumps(s) + "\n" for s in steps))
    canonical = machine.home / agy.TRANSCRIPT
    canonical.parent.mkdir(parents=True)
    changes: dict[str, Any] = {}
    if place == "foreign":
        changes["transcriptPath"] = str(elsewhere)
    elif place == "symlink":
        canonical.symlink_to(elsewhere)
    elif place == "hardlink":
        os.link(elsewhere, canonical)
    stderr = machine.turn_once(**changes)
    assert GAP in stderr
    assert machine.turns() == [] and agy.ANSWER.encode() not in machine.stored()


@pytest.mark.parametrize(
    "stop",
    [
        {"continuationActive": True, "executionNum": 1},
        {"terminationReason": "USER_CANCELED"},
        {"fullyIdle": False},
        {"error": "model unavailable"},
    ],
)
def test_an_unfinished_turn_records_nothing_and_leaves_nothing_behind(
    machine: Machine, stop: dict[str, Any]
) -> None:
    first = agy.turn(0, agy.PROMPT, agy.OUTPUT, agy.ANSWER)
    agy.write(machine.home, first)
    assert GAP in machine.turn_once(**stop)
    assert machine.turns() == []
    second = agy.turn(5, "next prompt", "1: kiwi", "kiwi", system=False)
    agy.write(machine.home, first + second)
    machine.turn_once("next prompt", first=5, system=False)
    [turn] = machine.turns()
    assert messages(turn)[0] == ("user", "next prompt")
    assert agy.PROMPT.encode() not in machine.stored()


@pytest.mark.parametrize("mode", ["off", "paused"])
def test_capture_off_and_pause_open_no_transcript(machine: Machine, mode: str) -> None:
    binary = machine.binary
    install(binary, capture_profile("off" if mode == "off" else "local"))
    bind(binary, "--root", str(binary.directory / "knowledge"))
    history = binary.directory / "history"
    bind(binary, "--root", str(history), "--capture", "local", source="history")
    # Were the transcript checked, this link would be reported as a gap.
    elsewhere = machine.home / "elsewhere.jsonl"
    elsewhere.write_text("")
    canonical = machine.home / agy.TRANSCRIPT
    canonical.parent.mkdir(parents=True)
    canonical.symlink_to(elsewhere)
    profile = ("--profile", "portable", "--json")
    first = machine.hook("PreInvocation", 0, *profile)
    assert first.returncode == 0, first.stderr
    if mode == "paused":
        conversation = json.loads(first.stdout)["session_id"]
        assert binary.json("record", "pause", conversation)["disposition"] == (
            "capture_paused"
        )
    runs = [machine.hook(e, 0, *profile) for e in ("PostToolUse", "Stop")]
    expected = "capture_off" if mode == "off" else "capture_paused"
    for run in runs:
        assert run.returncode == 0, run.stderr
        assert json.loads(run.stdout)["disposition"].startswith(expected)
    assert GAP not in "".join(r.stderr for r in [first, *runs])
    assert not list((binary.home / "profile-spool").glob("*.agy"))


def test_a_profile_records_the_turn_through_its_capture_filter(
    machine: Machine,
) -> None:
    binary = machine.binary
    policy = 'fields = ["prompt", "assistant", "tool_inputs"]\n'
    install(binary, capture_profile("local", policy))
    bind(binary, "--root", str(binary.directory / "knowledge"))
    history = binary.directory / "history"
    bind(binary, "--root", str(history), "--capture", "local", source="history")
    agy.write(machine.home, agy.turn(0, agy.PROMPT, agy.OUTPUT, agy.ANSWER))
    profile = ("--profile", "portable", "--json")
    for event, index in (("PreInvocation", 0), ("PostToolUse", 0), ("Stop", 0)):
        run = machine.hook(event, index, *profile)
        assert run.returncode == 0 and GAP not in run.stderr, run.stderr
    stop = json.loads(run.stdout)
    assert stop["disposition"] in {"recorded", "pending"}
    kept = b"".join(
        p.read_bytes()
        for p in binary.directory.rglob("*")
        if p.is_file()
        if "history" in p.parts or "profile-spool" in p.parts
    )
    assert agy.ANSWER.encode() in kept or stop["disposition"] == "pending"
    assert b"banana split" not in kept  # tool outputs are not in the policy


LINT = {
    "lint": {
        "PostToolUse": [{"matcher": "run_command", "hooks": [{"command": "./lint.sh"}]}]
    }
}


def setup(
    machine: Machine, level: str, *extra: str
) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [
            str(machine.binary.executable),
            "setup",
            "--client",
            "agy",
            "--level",
            level,
            *extra,
        ],
        cwd=machine.work,
        env=machine.binary.environment(),
        capture_output=True,
        text=True,
        timeout=60,
        check=False,
    )


def hooks_file(machine: Machine, level: str) -> Path:
    if level == "user":
        return machine.home / ".gemini" / "config" / "hooks.json"
    return machine.work / ".agents" / "hooks.json"


def plant(path: Path, document: Any) -> str:
    path.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(document, indent=2) + "\n"
    path.write_text(text)
    return text


@pytest.mark.parametrize("level", ["user", "project"])
def test_the_hook_group_installs_beside_other_hooks_and_refreshes(
    machine: Machine, level: str
) -> None:
    (machine.home / ".gemini" / "config").mkdir(parents=True)
    path = hooks_file(machine, level)
    plant(path, LINT)
    preview = setup(machine, level)
    assert preview.returncode == 0, preview.stderr
    assert json.loads(path.read_text()) == LINT
    first = setup(machine, level, "--write", "--json")
    assert first.returncode == 0, first.stdout + first.stderr
    document = json.loads(path.read_text())
    assert list(document) == ["lint", "neosian"] and document["lint"] == LINT["lint"]
    group = document["neosian"]
    assert set(group) == {"SessionStart", "PreInvocation", "PostToolUse", "Stop"}
    command = group["Stop"][0]["command"]
    assert " record " in command and "--agent agy" in command
    assert group["PostToolUse"] == [
        {"matcher": "*", "hooks": [{"type": "command", "command": command}]}
    ]
    written = path.read_bytes()
    assert setup(machine, level, "--write").returncode == 0
    assert path.read_bytes() == written
    status = subprocess.run(
        [str(machine.binary.executable), "status", "--json"],
        cwd=machine.work,
        env=machine.binary.environment(),
        capture_output=True,
        text=True,
        check=True,
    )
    [row] = [c for c in json.loads(status.stdout)["clients"] if c["client"] == "agy"]
    assert row["hooks_present"] is True and row["level"] in {level, "both"}
    if level == "user":
        # The refresh restores an event it lacks and keeps a person's switch.
        del group["Stop"]
        group["enabled"] = False
        plant(path, document)
        report = json.loads(machine.binary.run("setup", "--refresh", "--json").stdout)
        [agy_row] = [c for c in report["clients"] if c["client"] == "agy"]
        assert agy_row["result"] == "updated"
        refreshed = json.loads(path.read_text())["neosian"]
        assert refreshed["enabled"] is False
        assert refreshed["Stop"] == [{"type": "command", "command": command}]


def test_a_user_install_moves_the_project_group_and_a_project_one_is_refused(
    machine: Machine,
) -> None:
    (machine.home / ".gemini" / "config").mkdir(parents=True)
    project = hooks_file(machine, "project")
    plant(project, LINT)
    assert setup(machine, "project", "--write").returncode == 0
    user = setup(machine, "user", "--write", "--json")
    assert user.returncode == 0, user.stdout
    assert json.loads(user.stdout)["clients"][0]["hooks"]["displaced"] == str(project)
    assert json.loads(project.read_text()) == LINT
    refused = setup(machine, "project", "--write")
    assert refused.returncode == 1 and "both would record" in refused.stdout
    assert json.loads(project.read_text()) == LINT


@pytest.mark.parametrize(
    "document,reason",
    [
        ({"neosian": {"Stop": [{"command": "./mine.sh"}]}}, "taken by another"),
        ({"neosian": "on"}, "taken by another"),
        (
            {"mine": {"Stop": [{"command": "neosian record --agent agy"}]}},
            "both would record",
        ),
        ("[", "not valid JSON"),
    ],
)
def test_a_hooks_file_neosian_cannot_own_is_refused_with_nothing_written(
    machine: Machine, document: Any, reason: str
) -> None:
    config = machine.home / ".gemini" / "config"
    config.mkdir(parents=True)
    path = hooks_file(machine, "user")
    text = document if isinstance(document, str) else plant(path, document)
    path.write_text(text)
    result = setup(machine, "user", "--write", "--json")
    assert result.returncode == 1
    assert reason in json.loads(result.stdout)["clients"][0]["hooks"]["error"]
    assert sorted(p.name for p in config.iterdir()) == ["hooks.json"]
    assert path.read_text() == text


def test_a_failed_hooks_write_puts_the_registration_back(machine: Machine) -> None:
    config = machine.home / ".gemini" / "config"
    config.mkdir(parents=True)
    registration = config / "mcp_config.json"
    registration.write_text("")
    # A link whose target is gone passes the checks and fails the write.
    (config / "hooks.json").symlink_to(config / "gone" / "hooks.json")
    result = setup(machine, "user", "--write", "--json")
    assert result.returncode == 1
    row = json.loads(result.stdout)["clients"][0]
    assert "nothing this run wrote was kept" in row["hooks"]["error"]
    assert "put back because the other half failed" in row["mcp"]["error"]
    assert registration.read_text() == ""
    assert sorted(p.name for p in config.iterdir()) == ["hooks.json", "mcp_config.json"]
