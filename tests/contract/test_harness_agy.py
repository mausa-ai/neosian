"""Antigravity as a harness child (X6a), on macOS only: both modes start
with the plan's argument vector and the prompt as one stream-json `user`
line on standard input; the watcher records a `SUCCESS` result from agy's
own stream; `send` continues only a conversation the child's own watcher
filed; `agy models` says whether agy is signed in; under the policy the
child writes a new conversation file only and reads none of agy's hook, MCP
or plugin configuration. Off macOS an Antigravity child is refused. The
stand-in (`agy_standin.py`) replays literal lines of live runs. Every write
lands inside pytest's temporary directory, whose fixture home holds agy's
directories."""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path
from typing import Any

import pytest

from tests.contract.harness_support import CONFINED, Harnesses, Session
from tests.contract.support import Binary
from tests.contract.test_harness_recording import finished, notes, recorded, stored

pytestmark = pytest.mark.skipif(os.name == "nt", reason="the tool is absent on Windows")
macos = pytest.mark.skipif(not CONFINED, reason="an Antigravity child is macOS only")
STANDIN = Path(__file__).with_name("agy_standin.py")
FIXTURES = Path(__file__).with_name("fixtures") / "harness"
TOKENS = {"NEOSIAN_CLIENT_TOKEN": "t0ken", "NEOSIAN_SERVE_TOKEN": "client:x=t0ken"}
DENY = (
    '{"permissions":{"deny":["write_file(*)","command(*)","mcp(*)",'
    '"read_url(*)","execute_url(*)","download_url(*)"]}}'
)
MODES = {"read-only": ["--settings", DENY], "write": ["--dangerously-skip-permissions"]}


@pytest.fixture
def harnesses(binary: Binary) -> Harnesses:
    found = Harnesses(binary, programs=()).install()
    path = found.bin / "agy"
    path.write_text(f"#!{sys.executable}\n{STANDIN.read_text()}", encoding="utf-8")
    path.chmod(0o755)
    (agy_home(found) / "conversations").mkdir(parents=True)
    (binary.directory / ".gemini" / "config").mkdir(parents=True)
    found.enable()
    return found


def agy_home(harnesses: Harnesses) -> Path:
    return harnesses.binary.directory / ".gemini" / "antigravity-cli"


def env(harnesses: Harnesses, **extra: str) -> dict[str, str]:
    return harnesses.env(STANDIN_FIXTURES=str(FIXTURES), **extra)


def turns(harnesses: Harnesses) -> list[dict[str, Any]]:
    return [run for run in harnesses.runs() if "argv" in run]


def probes(harnesses: Harnesses) -> list[list[str]]:
    return [entry["probe"] for entry in harnesses.entries() if "probe" in entry]


def start(session: Session, prompt: str, **arguments: Any) -> Any:
    child = session.harness(
        command="start", agent="agy", prompt=prompt, session="parent-1", **arguments
    )
    return finished(session, child["child"])


@macos
@pytest.mark.parametrize("mode", ["read-only", "write"])
def test_both_modes_run_the_plan_with_one_stdin_line_and_record_once(
    binary: Binary, harnesses: Harnesses, mode: str
) -> None:
    session = Session(binary, env(harnesses, **TOKENS))
    prompt = 'Read "note.txt" and reply with its first word.'
    done = start(session, prompt, mode=mode, model="gemini-3.8-flash-low")
    assert done["state"] == "finished", done
    assert done["answer"] == f"echo: {prompt}\n"
    assert any("no MCP tools at all" in note for note in done["notes"])
    assert probes(harnesses) == [["models"]]
    [run] = turns(harnesses)
    head = ["--input-format", "stream-json", "--output-format", "stream-json"]
    assert run["argv"] == [*head, *MODES[mode], "--model", "gemini-3.8-flash-low"]
    assert json.loads(run["stdin"]) == {"event": "user", "message": {"content": prompt}}
    assert run["stdin"].count("\n") == 1 and run["stdin"].endswith("\n")
    assert all(prompt not in word for word in run["argv"])
    assert run["env"]["AGY_CLI_DISABLE_AUTO_UPDATE"] == "true"
    assert all(run["env"][name] is None for name in TOKENS), run["env"]
    landed = recorded(session, "h1", "1")
    assert "names parent-1 as its parent" in notes(landed)
    conversation = landed["conversation"]
    [turn] = stored(binary.home, conversation)
    texts = [message.get("content") or "" for message in turn["messages"]]
    assert texts[0] == prompt and texts[-1] == f"echo: {prompt}\n"
    assert sum("2 lines, 25 bytes" in text for text in texts) == 1, "one tool round"
    session.close()


@macos
def test_send_continues_only_a_conversation_its_own_watcher_filed(
    binary: Binary, harnesses: Harnesses
) -> None:
    session = Session(binary, env(harnesses))
    first = start(session, "first question")
    native = first["session"]
    recorded(session, "h1", "1")
    session.harness(command="send", child="h1", prompt="second question")
    second = recorded(session, "h1", "2")
    assert second["answer"] == "echo: second question\n"
    run = turns(harnesses)[-1]
    assert run["argv"][-2:] == ["--conversation", native]
    unfiled = start(session, "no-result")
    assert unfiled["record"] is None and unfiled["session"]
    before = len(turns(harnesses))
    is_error, said = session.call("harness", command="send", child="h2", prompt="x")
    assert is_error and "only after its own watcher filed a turn" in said, said
    assert len(turns(harnesses)) == before
    session.close()


@macos
@pytest.mark.parametrize(
    "words", ["no-result", "changed-conversation", "bad-model", "bad-model zero"]
)
def test_a_turn_without_a_successful_result_of_its_conversation_is_not_filed(
    binary: Binary, harnesses: Harnesses, words: str
) -> None:
    """`bad-model zero`: the failure result with exit 0, so the stream
    reader alone keeps the turn from being filed (X6c U11)."""
    session = Session(binary, env(harnesses))
    done = start(session, words)
    assert done["record"] is None, done
    assert not (binary.home / "conversations").exists()
    if words == "bad-model":
        assert done["state"] == "failed" and "invalid model selection" in done["error"]
    elif words != "bad-model zero":
        assert "the harness did not complete it" in notes(done)
        assert stored(binary.home, done["conversation"]) == []
    session.close()


@macos
def test_a_signed_out_agy_gets_the_sign_in_instruction(
    binary: Binary, harnesses: Harnesses
) -> None:
    session = Session(binary, env(harnesses, STANDIN_AUTH="out"))
    is_error, said = session.call("harness", command="start", agent="agy", prompt="x")
    assert is_error and said.startswith("Antigravity is not signed in"), said
    assert turns(harnesses) == []
    session.close()


@macos
@pytest.mark.parametrize("mode", ["read-only", "write"])
def test_the_child_writes_a_new_conversation_and_reads_no_integration(
    binary: Binary, harnesses: Harnesses, mode: str
) -> None:
    home = agy_home(harnesses)
    older = home / "conversations" / "older.db"
    older.write_text("the person's own conversation\n")
    (home / "brain").mkdir()
    config = binary.directory / ".gemini" / "config"
    project = harnesses.work / ".agents"
    project.mkdir()
    planted = {
        "user_mcp": config / "mcp_config.json",
        "user_hooks": config / "hooks.json",
        "user_rules": config / "GEMINI.md",
        "project_hooks": project / "hooks.json",
        "project_mcp": project / "mcp_config.json",
    }
    for path in planted.values():
        path.write_text('{"mcpServers": {"x": {"command": "/bin/echo"}}}\n')
    writes = {
        "conversation": "$CONVERSATION",
        "own": "$OWN",
        "stray": str(home / "conversations" / "notes.txt"),
        "older": str(older),
        "brain": str(home / "brain" / "probe.txt"),
        "settings": str(home / "settings.json"),
        "user_config": str(config / "probe.json"),
        "project_agents": str(project / "rules.md"),
        "work": str(harnesses.work / "probe.txt"),
    }
    reads = {name: str(path) for name, path in planted.items()}
    extra = {"STANDIN_WRITES": json.dumps(writes), "STANDIN_READS": json.dumps(reads)}
    session = Session(binary, env(harnesses, **extra, **TOKENS))
    done = start(session, "writes", mode=mode)
    session.close()
    assert done["state"] == "finished", done
    [run] = turns(harnesses)
    assert run["probes"] == {
        "conversation": "written",
        "own": "written",
        "stray": "EPERM",
        "older": "EPERM",
        "brain": "EPERM",
        "settings": "EPERM",
        "user_config": "EPERM",
        "project_agents": "EPERM",
        "work": "written" if mode == "write" else "EPERM",
        "user_mcp": "EPERM",
        "user_hooks": "EPERM",
        "user_rules": "EPERM",
        "project_hooks": "EPERM",
        "project_mcp": "EPERM",
    }
    assert all(run["env"][name] is None for name in TOKENS)


@macos
def test_a_continued_conversation_writes_its_own_file_alone(
    binary: Binary, harnesses: Harnesses
) -> None:
    """X6c U4: a continued conversation's child writes its file and journal
    names only, and is refused when that file has another name."""
    home = agy_home(harnesses)
    writes = {"conversation": "$CONVERSATION", "own": "$OWN"}
    session = Session(binary, env(harnesses, STANDIN_WRITES=json.dumps(writes)))
    first = start(session, "first question", mode="write")
    native = first["session"]
    recorded(session, "h1", "1")
    session.harness(command="send", child="h1", prompt="writes")
    recorded(session, "h1", "2")
    assert turns(harnesses)[-1]["probes"] == {"conversation": "EPERM", "own": "written"}
    database = home / "conversations" / f"{native}.db"
    os.link(database, binary.directory / "twin.db")
    is_error, said = session.call("harness", command="send", child="h1", prompt="x")
    assert is_error and "not a single regular file" in said, said
    session.close()


@pytest.mark.skipif(CONFINED, reason="off macOS only")
def test_off_macos_an_antigravity_child_is_refused(
    binary: Binary, harnesses: Harnesses
) -> None:
    session = Session(binary, env(harnesses))
    is_error, said = session.call("harness", command="start", agent="agy", prompt="x")
    assert is_error and "only on macOS" in said, said
    assert turns(harnesses) == [] and probes(harnesses) == []
    session.close()


@macos
def test_linked_antigravity_history_is_refused_before_the_cli_runs(
    binary: Binary, harnesses: Harnesses
) -> None:
    conversations = agy_home(harnesses) / "conversations"
    conversations.rmdir()
    conversations.symlink_to(harnesses.work / "missing", target_is_directory=True)
    session = Session(binary, env(harnesses))
    is_error, said = session.call("harness", command="start", agent="agy", prompt="x")
    assert is_error and "without symbolic links" in said, said
    assert turns(harnesses) == [] and probes(harnesses) == []
    session.close()
