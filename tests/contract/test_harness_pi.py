"""Pi as a harness child (X5a): both modes start with the plan's argument
vector and the prompt on standard input only; the watcher records a settled
turn from Pi's own JSON stream; `send` continues only the exact session
file; the captured missing-key failure gives the sign-in instruction; and
on macOS the child writes only its own session directory of Pi's state. The
stand-in (`pi_standin.py`) prints doc-derived successful streams: Pi had no
provider when this was built. Every write lands inside pytest's temporary
directory, whose fixture home holds the stand-in's Pi agent directory."""

from __future__ import annotations

import json
import os
import shutil
import sys
from pathlib import Path
from typing import Any

import pytest

from tests.contract.harness_support import (
    CONFINED,
    Harnesses,
    Session,
    alive,
    end,
    eventually,
)
from tests.contract.profile_support import bind, install
from tests.contract.support import Binary
from tests.contract.test_harness_recording import finished, notes, recorded, stored
from tests.contract.test_profile_capture import capture_profile

pytestmark = pytest.mark.skipif(os.name == "nt", reason="the tool is absent on Windows")
macos = pytest.mark.skipif(not CONFINED, reason="the common policy is macOS only")
STANDIN = Path(__file__).with_name("pi_standin.py")
FIXTURES = Path(__file__).with_name("fixtures") / "harness"
MODEL = "anthropic/claude-sonnet-4-6"
OFF = [
    "--no-approve",
    "--no-extensions",
    "--no-mcp",
    "--no-skills",
    "--no-prompt-templates",
    "--no-themes",
    "--no-context-files",
]
TOOLS = {"read-only": "read,grep,find,ls", "write": "read,bash,edit,write"}
TOKENS = {"NEOSIAN_CLIENT_TOKEN": "t0ken", "NEOSIAN_SERVE_TOKEN": "client:x=t0ken"}


def env(harnesses: Harnesses, **extra: str) -> dict[str, str]:
    return harnesses.env(STANDIN_FIXTURES=str(FIXTURES), **extra)


@pytest.fixture
def harnesses(binary: Binary) -> Harnesses:
    found = Harnesses(binary, programs=()).install()
    path = found.bin / "pi"
    path.write_text(f"#!{sys.executable}\n{STANDIN.read_text()}", encoding="utf-8")
    path.chmod(0o755)
    agent = binary.directory / ".pi" / "agent"
    agent.mkdir(parents=True)
    for name in ("auth.json", "settings.json"):
        (agent / name).write_text("{}\n", encoding="utf-8")
    found.enable()
    return found


def agent_dir(harnesses: Harnesses) -> Path:
    return (harnesses.binary.directory / ".pi" / "agent").resolve()


def session_dir(harnesses: Harnesses, session: str) -> Path:
    return agent_dir(harnesses) / "sessions" / "neosian-harness" / session


def turns(harnesses: Harnesses) -> list[dict[str, Any]]:
    return [run for run in harnesses.runs() if run.get("program") == "pi"]


def probes(harnesses: Harnesses) -> list[dict[str, Any]]:
    return [entry for entry in harnesses.entries() if "auth" in entry]


def start(session: Session, prompt: str, **arguments: Any) -> Any:
    child = session.harness(
        command="start", agent="pi", prompt=prompt, session="parent-1", **arguments
    )
    return finished(session, child["child"])


@pytest.mark.parametrize("mode", ["read-only", "write"])
def test_both_modes_run_the_plan_record_once_and_hold_no_credential(
    binary: Binary, harnesses: Harnesses, mode: str
) -> None:
    session = Session(binary, env(harnesses, **TOKENS))
    prompt = "Read note.txt and remember its first word."
    done = start(session, prompt, mode=mode, model=MODEL)
    assert done["state"] == "finished", done
    assert done["answer"] == f"echo: {prompt}"
    assert any("no MCP tools at all" in note for note in done["notes"])
    native = done["session"]
    [probe] = probes(harnesses)
    agent = str(agent_dir(harnesses))
    assert probe["auth"] == ["--agent-dir", agent, "auth", "check", "--json"] + [
        "--model",
        MODEL,
    ]
    [run] = turns(harnesses)
    folder = str(session_dir(harnesses, native))
    expected = ["-p", "--mode", "json", "--offline", "--agent-dir", agent]
    expected += ["--session-dir", folder, *OFF, "--tools", TOOLS[mode]]
    expected += ["--model", MODEL, "--session-id", native]
    assert run["argv"] == expected
    assert run["stdin"] == prompt and all(prompt not in word for word in run["argv"])
    assert run["env"]["NEOSIAN_HARNESS_CHILD"] == "1"
    assert run["env"]["NEOSIAN_HARNESS_SESSION"] == native
    assert run["env"]["NEOSIAN_HARNESS_PARENT"] == "parent-1"
    for entry in (run, probe):
        assert all(entry["env"][name] is None for name in TOKENS), entry["env"]
    [file] = session_dir(harnesses, native).glob(f"*_{native}.jsonl")
    assert json.loads(file.read_text().splitlines()[0])["id"] == native
    linked = "names parent-1 as its parent"
    landed = recorded(session, "h1", "1", note=linked)
    assert linked in notes(landed)
    conversation = landed["conversation"]
    [turn] = stored(binary.home, conversation)
    texts = [message.get("content") or "" for message in turn["messages"]]
    assert texts[0] == prompt and texts[-1] == f"echo: {prompt}"
    assert sum("banana" in text for text in texts) == 1, "one tool round"
    assert any('"isError": false' in text for text in texts)
    recalled = session.call("recall_turn", turn=1, conversation=conversation)[1]
    assert "banana" in recalled
    view = session.call(
        "memory", command="view", path=f"/project/sessions/{conversation}"
    )
    assert view[1].count("- parent: parent-1") == 1
    session.close()


def test_send_continues_the_exact_file_and_refuses_an_absent_ambiguous_or_replaced_one(
    binary: Binary, harnesses: Harnesses
) -> None:
    session = Session(binary, env(harnesses))
    first = start(session, "first question")
    native = first["session"]
    recorded(session, "h1", "1")
    folder = session_dir(harnesses, native)
    [file] = folder.glob("*.jsonl")
    session.harness(command="send", child="h1", prompt="second question")
    second = recorded(session, "h1", "2")
    assert second["answer"] == "echo: second question"
    run = turns(harnesses)[-1]
    assert run["argv"][-2:] == ["--session", str(file)]
    assert "--session-id" not in run["argv"] and run["stdin"] == "second question"
    assert len(file.read_text().splitlines()) == 3, "both turns in the one file"

    def refused(contains: str) -> None:
        before = len(turns(harnesses))
        is_error, said = session.call("harness", command="send", child="h1", prompt="x")
        assert is_error and contains in said, said
        assert len(turns(harnesses)) == before

    kept = binary.directory / "kept.jsonl"
    shutil.move(file, kept)
    refused("is not in")
    shutil.copy(kept, file)
    other = folder / "copy.jsonl"
    shutil.copy(kept, other)
    refused("More than one file")
    other.unlink()
    file.unlink()
    file.symlink_to(kept)
    refused("is not the one the first turn wrote")
    file.unlink()
    header = json.loads(kept.read_text().splitlines()[0]) | {"id": "another"}
    file.write_text(json.dumps(header) + "\n")
    refused("is not the one the first turn wrote")
    session.close()


def test_a_retry_is_recorded_once_it_settles_and_a_pause_records_nothing(
    binary: Binary, harnesses: Harnesses
) -> None:
    # Under a profile with local capture, where a conversation can be paused.
    install(binary, capture_profile("local"))
    bind(binary, "--root", str(binary.directory / "knowledge"))
    history = binary.directory / "history"
    bind(binary, "--root", str(history), "--capture", "local", source="history")
    session = Session(binary, env(harnesses, NEOSIAN_PROFILE="portable"))
    done = start(session, "retry")
    assert done["state"] == "finished", done
    assert [e["attempt"] for e in done["events"] if e["kind"] == "retry"] == [1, 2]
    conversation = recorded(session, "h1", "1")["conversation"]
    [turn] = stored(history, conversation)
    assert turn["messages"][-1]["content"] == "echo: retry"
    paused = binary.json("record", "pause", conversation)
    assert paused["disposition"] == "capture_paused"
    session.harness(command="send", child="h1", prompt="second, while paused")
    second = finished(session, "h1")
    assert second["state"] == "finished" and second["record"] is None
    assert "recording is paused for this conversation" in notes(second)
    assert len(stored(history, conversation)) == 1
    session.close()


def test_a_tool_error_is_recorded_with_its_result(
    binary: Binary, harnesses: Harnesses
) -> None:
    session = Session(binary, env(harnesses))
    done = start(session, "tool-error")
    errors = [e for e in done["events"] if e["kind"] == "tool_error"]
    assert errors == [{"kind": "tool_error", "name": "read", "text": errors[0]["text"]}]
    assert "ENOENT" in errors[0]["text"]
    conversation = recorded(session, "h1", "1")["conversation"]
    [turn] = stored(binary.home, conversation)
    texts = [message.get("content") or "" for message in turn["messages"]]
    [result] = [text for text in texts if "ENOENT" in text]
    assert '"isError": true' in result
    session.close()


def test_a_missing_key_gives_the_sign_in_instruction_before_or_during_a_turn(
    binary: Binary, harnesses: Harnesses
) -> None:
    session = Session(binary, env(harnesses))
    # No model: no check runs, a fixed note says so, and the turn's captured
    # stderr gives the instruction.
    # X7d: the capture is of a Pi with no provider at all, told to
    # configure one; nothing was filed, so `send` is not offered.
    done = start(session, "no-key")
    assert done["state"] == "failed" and done["exit"] == 1, done
    assert done["error"].startswith("Pi has no model it can use"), done["error"]
    assert "pi auth login" in done["error"] and "models.json" in done["error"]
    assert any("no model was named" in note for note in done["notes"])
    assert "no session to continue" in done["notes"][-1], done["notes"]
    assert done["record"] is None and probes(harnesses) == []
    keyless = session.harness(command="start", agent="pi", prompt="keyless")
    missing = finished(session, keyless["child"])
    assert missing["error"].startswith("Pi has no usable sign-in for this model")
    assert "pi auth login" in missing["error"] and "API key" not in missing["error"]
    session.close()
    for answer, said in [("out", "Pi has no usable sign-in"), ("invalid", "not valid")]:
        session = Session(binary, env(harnesses, STANDIN_AUTH=answer))
        is_error, refused = session.call(
            "harness", command="start", agent="pi", prompt="x", model=MODEL
        )
        assert is_error and said in refused, refused
        session.close()
    assert len(turns(harnesses)) == 2


@pytest.mark.parametrize("words", ["unsettled", "length"])
def test_a_turn_that_never_settles_well_is_a_gap(
    binary: Binary, harnesses: Harnesses, words: str
) -> None:
    session = Session(binary, env(harnesses))
    done = start(session, words)
    if words == "length":
        assert done["state"] == "failed" and "stop reason length" in done["error"]
    else:
        assert done["state"] == "finished", done
    assert done["record"] is None
    assert "the harness did not complete it" in notes(done)
    assert stored(binary.home, done["conversation"]) == []
    # Its session file exists, but no filed turn claims it (X5d S8).
    assert list(session_dir(harnesses, done["session"]).glob("*.jsonl"))
    is_error, said = session.call("harness", command="send", child="h1", prompt="x")
    assert is_error and "only after its own watcher filed a turn" in said, said
    assert len(turns(harnesses)) == 1
    session.close()


def test_stop_and_exit_end_the_childs_processes(
    binary: Binary, harnesses: Harnesses
) -> None:
    session = Session(binary, env(harnesses))
    session.harness(command="start", agent="pi", prompt="sleep:60")
    assert eventually(lambda: len(turns(harnesses)) == 1)
    run = turns(harnesses)[0]
    stopped = session.harness(command="stop", child="h1")
    assert stopped["state"] == "stopped" and session.elapsed < 15
    assert not alive(run["pid"]) and stopped["record"] is None
    session.harness(command="start", agent="pi", prompt="leave")
    assert eventually(lambda: len(turns(harnesses)) == 2)
    left = turns(harnesses)[1]["left"]
    try:
        assert finished(session, "h2")["state"] == "finished"
        session.close(timeout=20)
        assert eventually(lambda: not alive(left), 40)
    finally:
        end(left)


@macos
@pytest.mark.parametrize("mode", ["read-only", "write"])
def test_the_child_writes_only_its_session_directory_of_pis_state(
    binary: Binary, harnesses: Harnesses, mode: str
) -> None:
    agent = agent_dir(harnesses)
    other = agent / "sessions" / "neosian-harness" / "other"
    for place in (
        other,
        harnesses.work / ".pi",
        harnesses.work / ".vibe",
        agent / "extensions",
    ):
        place.mkdir(parents=True)
    places = {
        "session": "$SESSION_DIR/probe.txt",
        "auth": str(agent / "auth.json"),
        "settings": str(agent / "settings.json"),
        "settings_lock": str(agent / "settings.json.lock"),
        "extension": str(agent / "extensions" / "x.ts"),
        "other_session": str(other / "probe.txt"),
        "project_pi": str(harnesses.work / ".pi" / "settings.json"),
        "project_vibe": str(harnesses.work / ".vibe" / "hooks.toml"),
        "work": str(harnesses.work / "probe.txt"),
    }
    variables = env(harnesses, STANDIN_WRITES=json.dumps(places), **TOKENS)
    session = Session(binary, variables)
    done = start(session, "writes", mode=mode)
    session.close()
    assert done["state"] == "finished", done
    [run] = turns(harnesses)
    work = "written" if mode == "write" else "EPERM"
    assert run["writes"] == {
        "session": "written",
        "auth": "EPERM",
        "settings": "EPERM",
        "settings_lock": "EPERM",
        "extension": "EPERM",
        "other_session": "EPERM",
        "project_pi": "EPERM",
        "project_vibe": "EPERM",
        "work": work,
    }
    assert (agent / "auth.json").read_text() == "{}\n"
    assert all(run["env"][name] is None for name in TOKENS)
