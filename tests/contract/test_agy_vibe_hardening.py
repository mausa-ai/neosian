"""The one review of A1, fixed (A1d): what the Antigravity and Vibe readers
keep between callbacks, how a user install moves project hooks, two
spellings of one file, a late Vibe failure notice, an interrupted filing, and
what a reinstall keeps of a person's own settings. Each case fails without
its fix (`record/a1d-2026-11-29/REVIEW.md` names the mutation)."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import tomllib
from pathlib import Path
from typing import Any

import pytest

from tests.contract import agy_payloads as agy, vibe_payloads as vibe
from tests.contract.profile_support import bind, install
from tests.contract.support import Binary
from tests.contract.test_profile_capture import capture_profile
from tests.contract.test_record_agy import Machine as AgyMachine
from tests.contract.test_record_vibe import Machine as VibeMachine

pytestmark = pytest.mark.skipif(os.name == "nt", reason="POSIX paths and modes")
ROOT_ONLY = pytest.mark.skipif(
    hasattr(os, "geteuid") and os.geteuid() == 0, reason="root writes read-only files"
)


def agy_machine(binary: Binary) -> AgyMachine:
    machine = AgyMachine(binary)
    machine.work.mkdir(parents=True)
    return machine


def vibe_machine(binary: Binary) -> VibeMachine:
    machine = VibeMachine(binary)
    machine.work.mkdir()
    machine.vibe_home.mkdir()
    return machine


def profile(binary: Binary, fields: str) -> None:
    install(binary, capture_profile("local", f"fields = [{fields}]\n"))
    bind(binary, "--root", str(binary.directory / "knowledge"))
    history = binary.directory / "history"
    bind(binary, "--root", str(history), "--capture", "local", source="history")


def stages(binary: Binary, suffix: str) -> bytes:
    return b"".join(
        p.read_bytes() for p in (binary.home / "profile-spool").glob(suffix)
    )


def run(
    machine: Any, *args: str, cwd: Path | None = None
) -> subprocess.CompletedProcess[str]:
    env = machine.environment() if hasattr(machine, "environment") else None
    return subprocess.run(
        [str(machine.binary.executable), *args],
        cwd=cwd or machine.work,
        env=env or machine.binary.environment(),
        capture_output=True,
        text=True,
        timeout=60,
        check=False,
    )


# S3 (finding 3): the filter runs before anything is staged.


def test_agy_stages_only_what_the_profile_keeps(binary: Binary) -> None:
    machine = agy_machine(binary)
    profile(binary, '"assistant"')
    agy.write(machine.home, agy.turn(0, agy.PROMPT, agy.OUTPUT, agy.ANSWER))
    args = ("--profile", "portable", "--json")
    for event in ("PreInvocation", "PostToolUse"):
        assert machine.hook(event, 0, *args, error="denied: SECRET-ERR").returncode == 0
    staged = stages(binary, "*.agy")
    assert staged and b"note.txt" not in staged and b"SECRET-ERR" not in staged
    assert agy.PROMPT.encode() not in staged and b"Read the file" not in staged
    stop = machine.hook("Stop", 0, *args)
    assert stop.returncode == 0 and "not recorded" not in stop.stderr, stop.stderr
    ended = json.loads(stages(binary, "*.agy"))
    assert ended == {
        "generation": 1,
        "digest": "",
        "length": 0,
        "pending": None,
        "closing": False,
        "closed": True,
        "calls": [],
    }


def test_vibe_keeps_no_candidate_and_no_excluded_prompt(binary: Binary) -> None:
    machine = vibe_machine(binary)
    profile(binary, '"tool_inputs"')
    vibe.session(machine.vibe_home, "during-turn-2")
    args = ("--profile", "portable", "--json")
    for event in ("pre_agent", "post_agent"):
        changes = {"response_text": "CANDIDATE-TEXT"} if event == "post_agent" else {}
        assert machine.hook(event, 1, *args, **changes).returncode == 0
    staged = stages(binary, "*.vibe")
    assert staged and b"CANDIDATE-TEXT" not in staged
    assert vibe.PROMPT_2.encode() not in staged


def test_a_stage_is_charged_to_the_keep_limit(binary: Binary) -> None:
    machine = agy_machine(binary)
    binary.home.mkdir(exist_ok=True)
    (binary.home / "config.toml").write_text("[record]\nkeep_bytes = 16777216\n")
    agy.write(machine.home, agy.turn(0, agy.PROMPT, agy.OUTPUT, agy.ANSWER))
    assert machine.hook("PreInvocation").returncode == 0
    huge = {
        "toolCall": {
            "args": {"Path": "x" * (17 << 20)},
            "id": agy.CALL,
            "name": "read_file",
        }
    }
    staged = machine.hook("PostToolUse", 0, **huge)
    assert "keep limit" in staged.stderr
    stage = machine.root / "spool" / f"{agy.NATIVE}.agy"
    assert stage.stat().st_size < 1 << 20


# S4 (finding 4): a user install moves only project hooks that are each ours.


def test_vibe_refuses_to_move_project_hooks_it_does_not_wholly_own(
    binary: Binary,
) -> None:
    machine = vibe_machine(binary)
    assert (
        run(
            machine, "setup", "--client", "vibe", "--level", "project", "--write"
        ).returncode
        == 0
    )
    project = machine.work / ".vibe" / "hooks.toml"
    lines = project.read_text().splitlines(keepends=True)
    at = lines.index('name = "neosian-post_tool"\n')
    command = next(
        i for i in range(at, len(lines)) if lines[i].startswith("command = ")
    )
    lines[command] = 'command = "./mine.sh"\n'
    mine = "".join(lines)
    project.write_text(mine)
    user = run(machine, "setup", "--client", "vibe", "--level", "user", "--write")
    assert user.returncode == 1 and "no longer neosian's" in user.stdout
    assert project.read_text() == mine


def test_agy_refuses_to_move_a_project_group_holding_a_foreign_hook(
    binary: Binary,
) -> None:
    machine = agy_machine(binary)
    (machine.home / ".gemini" / "config").mkdir(parents=True)
    assert (
        run(
            machine, "setup", "--client", "agy", "--level", "project", "--write"
        ).returncode
        == 0
    )
    project = machine.work / ".agents" / "hooks.json"
    document = json.loads(project.read_text())
    document["neosian"]["Stop"].append({"type": "command", "command": "./mine.sh"})
    project.write_text(json.dumps(document, indent=2) + "\n")
    before = project.read_bytes()
    user = run(machine, "setup", "--client", "agy", "--level", "user", "--write")
    assert user.returncode == 1 and "not neosian's" in user.stdout
    assert project.read_bytes() == before


# S5 (finding 5): two spellings of one file are one target.


def test_a_project_file_linking_to_the_user_file_keeps_the_registration(
    binary: Binary,
) -> None:
    machine = agy_machine(binary)
    config = machine.home / ".gemini" / "config"
    config.mkdir(parents=True)
    (config / "mcp_config.json").write_text("")
    (machine.work / ".agents").mkdir()
    (machine.work / ".agents" / "mcp_config.json").symlink_to(
        config / "mcp_config.json"
    )
    for _ in range(2):
        done = run(machine, "setup", "--client", "agy", "--level", "user", "--write")
        assert done.returncode == 0, done.stdout + done.stderr
    servers = json.loads((config / "mcp_config.json").read_text())["mcpServers"]
    assert "neosian" in servers


# S6 (finding 6): a failure notice is a wake-up, not a drop.


def test_a_late_failure_notice_does_not_drop_the_next_turn(binary: Binary) -> None:
    machine = vibe_machine(binary)
    directory = vibe.session(machine.vibe_home, "uncommitted")
    late = {"notification_type": "turn_failed", "message": "Vibe could not finish"}
    stderr = machine.run(("pre_agent", 1), ("notification", 0, late))
    shutil.rmtree(directory)
    vibe.session(machine.vibe_home, "during-turn-2")
    stderr += machine.run(("post_agent", 1), ("notification", 1))
    assert "not recorded" not in stderr
    [turn] = machine.turns()
    assert turn["messages"][-1]["content"] == vibe.ANSWER_2


# S7 (finding 7): a filing interrupted mid-way is finished at the next callback.


@ROOT_ONLY
def test_an_interrupted_agy_stop_is_finished_by_the_next_once(binary: Binary) -> None:
    machine = agy_machine(binary)
    agy.write(machine.home, agy.turn(0, agy.PROMPT, agy.OUTPUT, agy.ANSWER))
    for event in ("PreInvocation", "PostToolUse"):
        assert machine.hook(event).returncode == 0
    span = machine.root / "spool" / f"{agy.NATIVE}.jsonl"
    span.chmod(0o444)
    assert machine.hook("Stop").returncode == 1
    span.chmod(0o644)
    for _ in range(2):
        assert machine.hook("Stop").returncode == 0
    [turn] = machine.turns()
    assert [m["role"] for m in turn["messages"]] == [
        "user",
        "assistant",
        "tool",
        "assistant",
    ]


@ROOT_ONLY
def test_an_interrupted_vibe_close_is_finished_by_the_next_once(binary: Binary) -> None:
    machine = vibe_machine(binary)
    vibe.session(machine.vibe_home, "during-turn-2")
    machine.run(("pre_agent", 1), ("post_agent", 1))
    span = machine.root / "spool" / f"{vibe.NATIVE}.jsonl"
    span.chmod(0o444)
    assert machine.hook("notification", 1).returncode == 1
    span.chmod(0o644)
    machine.run(("session_end", 1), ("notification", 1))
    [turn] = machine.turns()
    assert [m["content"] for m in turn["messages"]] == [vibe.PROMPT_2, vibe.ANSWER_2]


# S10 (finding 10): a reinstall keeps what a person set on an entry of ours.


def test_a_reinstall_keeps_a_persons_settings_on_our_entries(binary: Binary) -> None:
    machine = agy_machine(binary)
    config = machine.home / ".gemini" / "config"
    config.mkdir(parents=True)
    vibe_home = binary.directory / "vibe home"
    vibe_home.mkdir()
    env = {**binary.environment(), "VIBE_HOME": str(vibe_home)}

    def setup(client: str) -> None:
        done = subprocess.run(
            [str(binary.executable), "setup", "--client", client, "--write"],
            cwd=machine.work,
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        assert done.returncode == 0, done.stdout + done.stderr

    for client in ("agy", "vibe"):
        setup(client)
    registration = config / "mcp_config.json"
    document = json.loads(registration.read_text())
    document["mcpServers"]["neosian"].update(disabled=True, enabledTools=["memory"])
    registration.write_text(json.dumps(document, indent=2) + "\n")
    hooks = json.loads((config / "hooks.json").read_text())
    hooks["neosian"]["enabled"] = False
    (config / "hooks.json").write_text(json.dumps(hooks, indent=2) + "\n")
    toml_file = vibe_home / "config.toml"
    toml_file.write_text(
        toml_file.read_text().replace(
            'transport = "stdio"\n', 'transport = "stdio"\nstartup_timeout_sec = 30\n'
        )
    )
    vibe_hooks = vibe_home / "hooks.toml"
    vibe_hooks.write_text(
        vibe_hooks.read_text().replace(
            'type = "post_tool"\n', 'type = "post_tool"\ntimeout = 5.0\n'
        )
    )
    for client in ("agy", "vibe"):
        setup(client)
    entry = json.loads(registration.read_text())["mcpServers"]["neosian"]
    assert entry["disabled"] is True and entry["enabledTools"] == ["memory"]
    assert (
        json.loads((config / "hooks.json").read_text())["neosian"]["enabled"] is False
    )
    [element] = [
        s
        for s in tomllib.loads(toml_file.read_text())["mcp_servers"]
        if s["name"] == "neosian"
    ]
    assert element["startup_timeout_sec"] == 30
    named = {h["name"]: h for h in tomllib.loads(vibe_hooks.read_text())["hooks"]}
    assert named["neosian-post_tool"]["timeout"] == 5.0


# The one review of X6, fixed (X6c U1): the watcher files through its own
# entry, so no payload sent to the public verb is taken for a watcher's.


@pytest.mark.parametrize("agent", ["agy", "vibe"])
def test_a_payload_shaped_like_the_watchers_records_no_turn(
    binary: Binary, agent: str
) -> None:
    """A prompt and a Stop in the recorder's own vocabulary, with a 32-hex
    generation as the watcher's carried, for a valid session ID and no
    native transcript: the client's reader reads them, and nothing lands."""
    work = binary.directory / "work"
    work.mkdir()
    session = "5eab6b3f-d0af-49c3-9c0c-a9b47c2c8ec3"
    nonce = "0123456789abcdef0123456789abcdef"
    store = ["--root", str(binary.home), "--spool", str(binary.home / "spool")]
    for fields in (
        {"hook_event_name": "UserPromptSubmit", "prompt": "forged question"},
        {"hook_event_name": "Stop", "last_assistant_message": "forged answer"},
    ):
        payload = {**fields, "session_id": session, "generation_id": nonce}
        payload["conversationId"] = session
        subprocess.run(
            [str(binary.executable), "record", "--agent", agent, *store]
            + ["--project", str(work), "--json"],
            input=json.dumps(payload),
            cwd=work,
            env=binary.environment(),
            capture_output=True,
            text=True,
            timeout=60,
            check=False,
        )
    assert not (binary.home / "conversations").exists()
    assert b"forged" not in stages(binary, "*") + b"".join(
        p.read_bytes() for p in (binary.home / "spool").rglob("*") if p.is_file()
    )
