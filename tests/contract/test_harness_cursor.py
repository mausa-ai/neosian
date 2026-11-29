"""Cursor as a harness child (X5b, X5c): on macOS both modes start with the
plan's argument vector and the prompt on standard input only, under the one
filesystem policy with Cursor's chats as its only state, no integration file
readable and no store credential; the watcher records a successful `result`
from Cursor's own stream; `send` resumes only a chat the child's own watcher
filed; `cursor-agent models`, never `status`, says whether Cursor is signed
in. Off macOS a Cursor child is refused. The stand-in (`cursor_standin.py`)
replays the literal lines of a live Cursor 2026.11.22 run, starts its
worker's socket and takes a resumed chat's claim lock as Cursor does (X7a).
Every write lands inside pytest's temporary directory, whose fixture home
holds the stand-in's Cursor directories, but Cursor's persistent-session
state, which Cursor keeps in /tmp/cursor-agent-persist-<uid>."""

from __future__ import annotations

import hashlib
import json
import os
import re
import sys
from pathlib import Path
from typing import Any

import pytest

from tests.contract.harness_support import CONFINED, Harnesses, Session
from tests.contract.support import Binary
from tests.contract.test_harness_recording import finished, notes, recorded, stored

pytestmark = pytest.mark.skipif(os.name == "nt", reason="the tool is absent on Windows")
macos = pytest.mark.skipif(not CONFINED, reason="a Cursor child starts only on macOS")
STANDIN = Path(__file__).with_name("cursor_standin.py")
FIXTURES = Path(__file__).with_name("fixtures") / "harness"
TOKENS = {"NEOSIAN_CLIENT_TOKEN": "t0ken", "NEOSIAN_SERVE_TOKEN": "client:x=t0ken"}
MODES = {"read-only": ["--mode", "ask"], "write": ["--force"]}


@pytest.fixture
def harnesses(binary: Binary) -> Harnesses:
    found = Harnesses(binary, programs=()).install()
    path = found.bin / "cursor-agent"
    path.write_text(f"#!{sys.executable}\n{STANDIN.read_text()}", encoding="utf-8")
    path.chmod(0o755)
    found.enable()
    return found


def env(harnesses: Harnesses, **extra: str) -> dict[str, str]:
    return harnesses.env(STANDIN_FIXTURES=str(FIXTURES), **extra)


def cursor_home(harnesses: Harnesses) -> Path:
    return harnesses.binary.directory.resolve() / ".cursor"


def trust(harnesses: Harnesses) -> None:
    """The workspace trusted as Cursor records it, outside the child."""
    work = str(harnesses.work.resolve())
    slug = re.sub("-+", "-", re.sub("[^a-zA-Z0-9]", "-", work)).strip("-")
    place = cursor_home(harnesses) / "projects" / slug
    place.mkdir(parents=True)
    (place / ".workspace-trusted").write_text("{}\n")


def chats_dir(harnesses: Harnesses) -> Path:
    """The workspace's chats directory, as Cursor names it."""
    work = str(harnesses.work.resolve()).encode()
    return cursor_home(harnesses) / "chats" / hashlib.md5(work).hexdigest()


def turns(harnesses: Harnesses) -> list[dict[str, Any]]:
    return [run for run in harnesses.runs() if "argv" in run]


def probes(harnesses: Harnesses) -> list[list[str]]:
    return [entry["probe"] for entry in harnesses.entries() if "probe" in entry]


def start(session: Session, prompt: str, **arguments: Any) -> Any:
    child = session.harness(
        command="start", agent="cursor", prompt=prompt, session="parent-1", **arguments
    )
    return finished(session, child["child"])


@macos
@pytest.mark.parametrize("mode", ["read-only", "write"])
def test_both_modes_run_the_plan_record_once_and_hold_no_credential(
    binary: Binary, harnesses: Harnesses, mode: str
) -> None:
    trust(harnesses)
    session = Session(binary, env(harnesses, **TOKENS))
    prompt = "Read note.txt and remember its first word."
    done = start(session, prompt, mode=mode)
    assert done["state"] == "finished", done
    assert done["answer"] == f"echo: {prompt}"
    assert any("no MCP tools at all" in n for n in done["notes"])
    assert probes(harnesses) == [["models"]], "status is never asked"
    [run] = turns(harnesses)
    work = str(harnesses.work.resolve())
    expected = ["-p", "--output-format", "stream-json", "--trust", "--workspace", work]
    assert run["argv"] == [*expected, "--sandbox", "disabled", *MODES[mode]]
    assert run["stdin"] == prompt and all(prompt not in word for word in run["argv"])
    assert run["env"]["NEOSIAN_HARNESS_CHILD"] == "1"
    assert run["env"]["NODE_DISABLE_COMPILE_CACHE"] == "1"
    assert all(run["env"][name] is None for name in TOKENS), run["env"]
    # X7c Y1: the fixture's data directory is long, so the worker falls in
    # the child's temporary directory, which is short and its own in /tmp.
    tmp = run["env"]["TMPDIR"]
    short = os.path.realpath("/tmp")
    assert re.fullmatch(re.escape(short) + r"/neosian-harness-\d+-[0-9a-f]{12}", tmp)
    assert run["worker_socket"].startswith(tmp + "/.cursor/"), run["worker_socket"]
    assert done["session"] == run["chat"]
    linked = "names parent-1 as its parent"
    landed = recorded(session, "h1", "1", note=linked)
    assert linked in notes(landed)
    conversation = landed["conversation"]
    [turn] = stored(binary.home, conversation)
    texts = [message.get("content") or "" for message in turn["messages"]]
    assert texts[0] == prompt and texts[-1] == f"echo: {prompt}"
    assert sum("banana" in text for text in texts) == 1, "one tool round"
    recalled = session.call("recall_turn", turn=1, conversation=conversation)[1]
    assert "banana" in recalled
    view = session.call(
        "memory", command="view", path=f"/project/sessions/{conversation}"
    )
    assert view[1].count("- parent: parent-1") == 1
    session.close()


@macos
def test_send_resumes_only_a_chat_its_own_watcher_filed(
    binary: Binary, harnesses: Harnesses
) -> None:
    trust(harnesses)
    session = Session(binary, env(harnesses))
    first = start(session, "first question")
    chat = first["session"]
    recorded(session, "h1", "1")
    session.harness(command="send", child="h1", prompt="second question")
    second = recorded(session, "h1", "2")
    # X7d: the resumed turn sees the first: the chat's store kept it.
    assert second["answer"] == "echo: second question (after: first question)"
    run = turns(harnesses)[-1]
    assert run["store_error"] is None and turns(harnesses)[0]["store_error"] is None
    assert run["argv"][-2:] == ["--resume", chat] and run["stdin"] == "second question"
    # A chat no longer Cursor's own is not resumed: gone, or a link to one.
    folder = chats_dir(harnesses) / chat
    kept = harnesses.binary.directory / "kept-chat"
    folder.rename(kept)
    before = len(turns(harnesses))
    for state in ("absent", "link"):
        if state == "link":
            folder.symlink_to(kept)
        is_error, said = session.call("harness", command="send", child="h1", prompt="x")
        assert is_error and "is not a real directory" in said, (state, said)
    assert len(turns(harnesses)) == before
    folder.unlink()
    kept.rename(folder)
    # A first turn that was not filed leaves its chat unclaimed.
    unfiled = start(session, "no-result")
    assert unfiled["record"] is None and unfiled["session"]
    before = len(turns(harnesses))
    is_error, said = session.call("harness", command="send", child="h2", prompt="x")
    assert is_error and "only after its own watcher filed a turn" in said, said
    assert len(turns(harnesses)) == before
    session.close()


@macos
@pytest.mark.parametrize("words", ["no-result", "changed-chat", "failed-result"])
def test_a_turn_without_a_successful_result_of_its_chat_is_not_filed(
    binary: Binary, harnesses: Harnesses, words: str
) -> None:
    trust(harnesses)
    session = Session(binary, env(harnesses))
    done = start(session, words)
    assert done["record"] is None, done
    assert "the harness did not complete it" in notes(done)
    if words == "failed-result":
        assert done["state"] == "failed"
    conversation = done["conversation"]
    assert conversation and stored(binary.home, conversation) == []
    session.close()


@macos
def test_a_stale_sign_in_is_signed_out_whatever_status_says(
    binary: Binary, harnesses: Harnesses
) -> None:
    trust(harnesses)
    session = Session(binary, env(harnesses, STANDIN_AUTH="stale"))
    is_error, said = session.call(
        "harness", command="start", agent="cursor", prompt="x"
    )
    assert is_error and said.startswith("Cursor is not signed in"), said
    assert "cursor-agent login" in said and turns(harnesses) == []
    session.close()
    # Any other failure of the listing is unknown: the turn starts, noted.
    session = Session(binary, env(harnesses, STANDIN_AUTH="network"))
    done = start(session, "listing failed")
    assert done["state"] == "finished"
    assert any("could not tell whether cursor is signed in" in n for n in done["notes"])
    session.close()
    # During a turn: empty stdout, exit 1 and Cursor's own line on stderr.
    session = Session(binary, env(harnesses))
    failed = start(session, "auth-fail")
    assert failed["state"] == "failed" and failed["exit"] == 1, failed
    assert failed["error"].startswith("Cursor is not signed in")
    session.close()


@macos
def test_an_untrusted_workspace_is_refused_before_cursor_runs(
    binary: Binary, harnesses: Harnesses
) -> None:
    session = Session(binary, env(harnesses))
    is_error, said = session.call(
        "harness", command="start", agent="cursor", prompt="x"
    )
    assert is_error and "Cursor does not trust" in said, said
    assert turns(harnesses) == []
    session.close()


@macos
@pytest.mark.parametrize("mode", ["read-only", "write"])
def test_the_child_writes_its_chat_and_reads_no_integration(
    binary: Binary, harnesses: Harnesses, mode: str
) -> None:
    trust(harnesses)
    home = cursor_home(harnesses)
    # In write mode the config root is moved: Cursor still reads ~/.cursor/mcp.json.
    config = home if mode == "read-only" else home.parent / "cursor-config"
    config.mkdir(exist_ok=True)
    project = harnesses.work / ".cursor"
    project.mkdir()
    planted = {"user_mcp": home / "mcp.json", "project_mcp": project / "mcp.json"}
    for path in planted.values():
        path.write_text('{"mcpServers": {"x": {"command": "/bin/echo"}}}\n')
    (home / "hooks.json").write_text('{"version": 1, "hooks": {}}\n')
    older = config / "chats" / chats_dir(harnesses).name / "older"
    older.mkdir(parents=True)
    (older / "store.db").write_text("the person's own chat\n")
    writes = {
        "chat": "$CHAT_DIR/store.db-wal",
        "chat_other": "$CHAT_DIR/probe.txt",
        "existing_chat": str(older / "store.db"),
        "cli_config": str(config / "cli-config.json"),
        "mcp": str(home / "mcp.json"),
        "project_cursor": str(project / "rules.md"),
        "work": str(harnesses.work / "probe.txt"),
    }
    reads = {name: str(path) for name, path in planted.items()}
    reads["hooks"] = str(home / "hooks.json")
    variables = env(
        harnesses,
        STANDIN_WRITES=json.dumps(writes),
        STANDIN_READS=json.dumps(reads),
        **TOKENS,
    )
    if mode == "write":
        variables["CURSOR_CONFIG_DIR"] = str(config)
    session = Session(binary, variables)
    done = start(session, "writes", mode=mode)
    session.close()
    assert done["state"] == "finished", done
    [run] = turns(harnesses)
    assert run["probes"] == {
        "chat": "written",
        "chat_other": "EPERM",
        "existing_chat": "EPERM",
        "cli_config": "EPERM",
        "mcp": "EPERM",
        "project_cursor": "EPERM",
        "work": "written" if mode == "write" else "EPERM",
        "user_mcp": "EPERM",
        "project_mcp": "EPERM",
        "hooks": "EPERM",
    }
    assert all(run["env"][name] is None for name in TOKENS)
    assert not (config / "cli-config.json").exists()


@pytest.mark.skipif(CONFINED, reason="off macOS only")
def test_off_macos_a_cursor_child_is_refused(
    binary: Binary, harnesses: Harnesses
) -> None:
    trust(harnesses)
    session = Session(binary, env(harnesses))
    is_error, said = session.call(
        "harness", command="start", agent="cursor", prompt="x"
    )
    assert is_error and "only on macOS" in said, said
    assert turns(harnesses) == [] and probes(harnesses) == []
    session.close()
