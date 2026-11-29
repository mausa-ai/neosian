"""Mistral Vibe as a harness child (X6a): both modes start with the plan's
argument vector, the prompt on standard input only and a private Vibe home
that neosian made for the child; the watcher records a turn that ends with
a committed assistant message from Vibe's own stream; `send` resumes only a
session the child's own watcher filed; a missing key gives the sign-in
instruction; on macOS the child writes only its private home. The
stand-in (`vibe_standin.py`) replays literal lines of live runs. Every
write lands inside pytest's temporary directory, whose fixture home holds
a Vibe home of the person's own."""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

import pytest

from tests.contract.harness_support import CONFINED, Harnesses, Session, eventually
from tests.contract.profile_support import PROFILE, install
from tests.contract.support import ADMIN, Binary
from tests.contract.test_harness_recording import (
    finished,
    notes,
    recorded,
    served,
    stored,
)

pytestmark = pytest.mark.skipif(os.name == "nt", reason="the tool is absent on Windows")
macos = pytest.mark.skipif(not CONFINED, reason="the common policy is macOS only")
STANDIN = Path(__file__).with_name("vibe_standin.py")
FIXTURES = Path(__file__).with_name("fixtures") / "harness"
# neosian's tools a read-only child may call: those that change nothing, and
# `memory` over read-only mounts (X7b).
READ_TOOLS = [
    "list_skills",
    "load_skill",
    "recall_turn",
    "search_history",
    "docs",
    "memory_history",
    "search_memory",
    "upkeep_review",
    "knowledge",
    "changes",
    "memory",
]
TOKENS = {"NEOSIAN_CLIENT_TOKEN": "t0ken", "NEOSIAN_SERVE_TOKEN": "client:x=t0ken"}
MODES = {
    "read-only": ["--approval-policy", "ask", "--enabled-tools", "read_file"],
    "write": ["--auto-approve"],
}


@pytest.fixture
def harnesses(binary: Binary) -> Harnesses:
    found = Harnesses(binary, programs=()).install()
    path = found.bin / "vibe"
    path.write_text(f"#!{sys.executable}\n{STANDIN.read_text()}", encoding="utf-8")
    path.chmod(0o755)
    own = binary.directory / ".vibe"
    own.mkdir()
    (own / "config.toml").write_text('active_model = "mine"\n')
    (own / "hooks.toml").write_text('[[hooks]]\nname = "x"\ntype = "pre_agent"\n')
    found.enable()
    return found


def env(harnesses: Harnesses, **extra: str) -> dict[str, str]:
    return harnesses.env(STANDIN_FIXTURES=str(FIXTURES), **extra)


def turns(harnesses: Harnesses) -> list[dict[str, Any]]:
    return [run for run in harnesses.runs() if run.get("program") == "vibe"]


def start(session: Session, prompt: str, **arguments: Any) -> Any:
    child = session.harness(
        command="start", agent="vibe", prompt=prompt, session="parent-1", **arguments
    )
    return finished(session, child["child"])


@pytest.mark.parametrize("mode", ["read-only", "write"])
def test_both_modes_run_the_plan_with_a_private_home_and_record_once(
    binary: Binary, harnesses: Harnesses, mode: str
) -> None:
    # An inherited switch never decides (X7c Y6).
    session = Session(binary, env(harnesses, VIBE_ENABLE_MCP="false", **TOKENS))
    prompt = "Read note.txt and reply with its first word."
    done = start(session, prompt, mode=mode, model="mistral-large-4-0")
    assert done["state"] == "finished", done
    assert done["answer"] == f"echo: {prompt}"
    assert any("has neosian's memory of its own" in n for n in done["notes"])
    [run] = turns(harnesses)
    work = str(harnesses.work.resolve())
    head = ["-p", "--output", "streaming", "--workdir", work]
    allowed = [f"neosian_{tool}" for tool in READ_TOOLS] if mode == "read-only" else []
    enabled = [word for tool in allowed for word in ("--enabled-tools", tool)]
    model = ["--model", "mistral-large-4-0"]
    assert run["argv"] == [*head, *MODES[mode], *enabled, *model]
    assert run["stdin"] == prompt and all(prompt not in word for word in run["argv"])
    home = Path(run["env"]["VIBE_HOME"])
    temp = Path(tempfile.gettempdir()).resolve()
    assert home.parent == temp and re.fullmatch(
        r"neosian-harness-\d+-vibe-[0-9a-f]{32}", home.name
    )
    assert home.stat().st_mode & 0o777 == 0o700
    assert run["env"]["VIBE_ENABLE_MCP"] == "true", "neosian's one server is on"
    [server] = run["mcp"]
    assert server["name"] == "neosian" and server["transport"] == "stdio"
    assert server["command"] == str(binary.executable.resolve())
    assert server["args"][0] == "mcp" and server["args"][-2:] == ["--actor", "mcp:vibe"]
    mounts = [
        server["args"][i + 1] for i, a in enumerate(server["args"]) if a == "--mount"
    ]
    assert mounts and all(m.endswith(",ro") == (mode == "read-only") for m in mounts)
    # The selection pinned, and in read-only the server read-only (X7c).
    assert "--pinned" in server["args"] and "--identity" not in server["args"]
    assert ("--read-only" in server["args"]) == (mode == "read-only")
    assert server["env"]["NEOSIAN_HARNESS_CHILD"] == "1"
    approved = sorted(run["tool_permissions"])
    assert approved == (sorted(allowed) if mode == "read-only" else [])
    assert run["env"]["VIBE_ENABLE_AUTO_UPDATE"] == "false"
    assert all(run["env"][name] is None for name in TOKENS), run["env"]
    landed = recorded(session, "h1", "1")
    assert "names parent-1 as its parent" in notes(landed)
    conversation = landed["conversation"]
    [turn] = stored(binary.home, conversation)
    texts = [message.get("content") or "" for message in turn["messages"]]
    assert texts[0] == prompt and texts[-1] == f"echo: {prompt}"
    assert sum("banana split" in text for text in texts) == 1, "one tool round"
    view = session.call(
        "memory", command="view", path=f"/project/sessions/{conversation}"
    )
    assert view[1].count("- parent: parent-1") == 1
    session.close()
    assert eventually(lambda: not home.exists(), 5), "forgotten with its child"


def test_send_resumes_only_a_session_its_own_watcher_filed(
    binary: Binary, harnesses: Harnesses
) -> None:
    session = Session(binary, env(harnesses))
    first = start(session, "first question")
    native = first["session"]
    recorded(session, "h1", "1")
    session.harness(command="send", child="h1", prompt="second question")
    second = recorded(session, "h1", "2")
    assert second["answer"] == "echo: second question"
    run = turns(harnesses)[-1]
    assert (
        run["argv"][-2:] == ["--resume", native] and run["stdin"] == "second question"
    )
    assert run["env"]["VIBE_HOME"] == turns(harnesses)[0]["env"]["VIBE_HOME"]
    unfiled = start(session, "no-commit")
    assert unfiled["record"] is None and unfiled["session"]
    before = len(turns(harnesses))
    is_error, said = session.call("harness", command="send", child="h2", prompt="x")
    assert is_error and "only after its own watcher filed a turn" in said, said
    assert len(turns(harnesses)) == before
    session.close()


@pytest.mark.parametrize(
    "words", ["no-commit", "changed-session", "unknown-model", "garbled", "hold"]
)
def test_a_turn_without_a_committed_answer_of_its_session_is_not_filed(
    binary: Binary, harnesses: Harnesses, words: str
) -> None:
    session = Session(binary, env(harnesses))
    done = start(session, words)
    assert done["record"] is None, done
    if words == "unknown-model":
        assert done["state"] == "failed" and done["exit"] == 1
        assert "Unknown model" in done["error"]
    else:
        assert "the harness did not complete it" in notes(done)
        assert stored(binary.home, done["conversation"]) == []
    session.close()


def test_a_denied_tool_is_recorded_and_a_missing_key_says_how_to_sign_in(
    binary: Binary, harnesses: Harnesses
) -> None:
    session = Session(binary, env(harnesses))
    done = start(session, "denied")
    conversation = recorded(session, "h1", "1")["conversation"]
    [turn] = stored(binary.home, conversation)
    assert any("tool_denied" in (m.get("content") or "") for m in turn["messages"])
    assert any(e.get("status") == "failed" for e in done["events"])
    missing = start(session, "no-key")
    assert missing["state"] == "failed" and missing["exit"] == 1
    assert missing["error"].startswith("Mistral Vibe has no API key")
    session.close()


@macos
@pytest.mark.parametrize("mode", ["read-only", "write"])
def test_the_child_writes_only_its_private_home(
    binary: Binary, harnesses: Harnesses, mode: str
) -> None:
    own = binary.directory / ".vibe"
    project = harnesses.work / ".vibe"
    project.mkdir()
    gemini = binary.directory / ".gemini" / "config"
    gemini.mkdir(parents=True)
    places = {
        "private": "$VIBE_HOME/logs/probe.txt",
        "private_hooks": "$VIBE_HOME/hooks.toml",
        "private_config": "$VIBE_HOME/config.toml",
        "private_plugins": "$VIBE_HOME/plugins",
        "own_config": str(own / "config.toml"),
        "own_hooks": str(own / "hooks.toml"),
        "project_vibe": str(project / "hooks.toml"),
        "agy_config": str(gemini / "hooks.json"),
        "work": str(harnesses.work / "probe.txt"),
    }
    session = Session(binary, env(harnesses, STANDIN_WRITES=json.dumps(places)))
    done = start(session, "writes", mode=mode)
    session.close()
    assert done["state"] == "finished", done
    [run] = turns(harnesses)
    assert run["writes"] == {
        "private": "written",
        "private_hooks": "EPERM",
        "private_config": "EPERM",
        "private_plugins": "EPERM",
        "own_config": "EPERM",
        "own_hooks": "EPERM",
        "project_vibe": "EPERM",
        "agy_config": "EPERM",
        "work": "written" if mode == "write" else "EPERM",
    }
    assert (own / "config.toml").read_text() == 'active_model = "mine"\n'


def test_each_launch_starts_from_a_fresh_home_keeping_only_its_session(
    binary: Binary, harnesses: Harnesses
) -> None:
    """X6c U3: what a turn left in the private home (a hook, a configuration,
    a plugin, as a child off macOS could write them) is gone at the next
    launch; only the continued session's own directory and the plugin pins
    Vibe needs to resume it survive, never an unpacked plugin package."""
    session = Session(binary, env(harnesses))
    first = start(session, "first question")
    native = first["session"]
    recorded(session, "h1", "1")
    home = Path(turns(harnesses)[0]["env"]["VIBE_HOME"])
    for planted in (
        "hooks.toml",
        "config.toml",
        "plugins/p/hooks.toml",
        "logs/session/plugins/packages/planted/hooks.toml",
        "logs/session/unified/other/meta.json",
    ):
        (home / planted).parent.mkdir(parents=True, exist_ok=True)
        (home / planted).write_text("planted\n")
    session.harness(command="send", child="h1", prompt="second question")
    recorded(session, "h1", "2")
    session.close()
    second = turns(harnesses)[-1]
    kept = [
        ".neosian-harness-child",
        "config.toml",
        "logs/session/plugins/blobs/e4",
        f"logs/session/plugins/data/{native}/vibe/state.json",
        "logs/session/plugins/manifests/e4.json",
        f"logs/session/unified/{native}/turns.jsonl",
    ]
    assert second["home"] == kept, second["home"]


def test_the_child_has_neosian_alone_and_cannot_change_memory(
    binary: Binary, harnesses: Harnesses
) -> None:
    """W3 (X7b): the one registered server is this neosian, which offers no
    `harness` tool; on macOS a write through it fails readably."""
    session = Session(binary, env(harnesses))
    read = start(session, "probe", mode="read-only")
    write = start(session, "probe-write", mode="write")
    session.close()
    assert read["state"] == write["state"] == "finished"
    [reading, writing] = turns(harnesses)
    assert "harness" not in reading["served"]["tools"]
    assert "search_memory" in reading["served"]["tools"]
    if CONFINED:
        answer = writing["served"]["write"]
        assert answer["isError"] and "not permitted" in answer["text"].lower(), answer


def test_a_store_reached_with_a_credential_registers_nothing(
    binary: Binary, harnesses: Harnesses
) -> None:
    """W3 (X7b): no child holds the store's credential, so nothing is
    registered and MCP stays off."""
    variables = env(
        harnesses,
        NEOSIAN_CLIENT_TOKEN=ADMIN,
        NEOSIAN_SERVE_TOKEN=f"client:contract={ADMIN}",
    )
    with served(binary) as server:
        session = Session(binary, variables, args=("--url", server.url))
        done = start(session, "first question")
        session.close()
    [run] = turns(harnesses)
    assert run["mcp"] == [] and run["env"]["VIBE_ENABLE_MCP"] == "false"
    assert any("has no neosian memory of its own" in n for n in done["notes"]), done


def bound_profile(binary: Binary, project: Path) -> Path:
    """The contract profile (one read-write mount, `/project`) with its
    knowledge in a local store, bound to `project`: its root."""
    install(binary, PROFILE)
    knowledge = binary.directory / "knowledge"
    for args in (("--source", "knowledge", "--root", str(knowledge)),):
        done = binary.run("profile", "bind", "portable", *args, "--write")
        assert done.returncode == 0, done.stderr
    done = binary.run(
        "profile", "bind", "portable", "--project", str(project), "--write"
    )
    assert done.returncode == 0, done.stderr
    return knowledge


def run_server(
    entry: dict[str, Any], cwd: Path, *calls: dict[str, Any]
) -> subprocess.CompletedProcess[str]:
    """The registered server started as Vibe starts it, answering
    `initialize` and then each tool call."""
    keep = ("HOME", "LOGNAME", "PATH", "SHELL", "TERM", "USER")
    variables = {k: os.environ[k] for k in keep if k in os.environ} | entry["env"]
    lines = [{"jsonrpc": "2.0", "id": 1, "method": "initialize"}] + [
        {"jsonrpc": "2.0", "id": 2 + n, "method": "tools/call", "params": call}
        for n, call in enumerate(calls)
    ]
    return subprocess.run(
        [*shlex_split(entry["command"]), *entry["args"]],
        input="".join(json.dumps(line) + "\n" for line in lines),
        capture_output=True,
        text=True,
        env=variables,
        cwd=cwd,
        timeout=30,
        check=False,
    )


def shlex_split(command: str) -> list[str]:
    import shlex

    return shlex.split(command)


def test_a_read_only_childs_server_refuses_a_write_under_a_read_write_profile(
    binary: Binary, harnesses: Harnesses
) -> None:
    """X7c Y2: under a profile whose mount is read-write, a read-only child's
    server opens it read-only and refuses a `memory` write sent to it by
    name, before any filesystem policy is reached, so off macOS too."""
    knowledge = bound_profile(binary, harnesses.work)
    session = Session(binary, env(harnesses))
    done = start(session, "probe write-at:/project/from-child.md", mode="read-only")
    session.close()
    assert done["state"] == "finished", done
    [run] = turns(harnesses)
    [server] = run["mcp"]
    args = server["args"]
    assert args[args.index("--profile") + 1] == "portable" and "--mount" not in args
    assert "--read-only" in args and len(args[args.index("--identity") + 1]) == 64
    answer = run["served"]["write"]
    assert answer["isError"] and "is read-only" in answer["text"], answer
    assert "not permitted" not in answer["text"].lower(), "refused by the server"
    assert (
        "memory" in run["served"]["tools"] and "handoff" not in run["served"]["tools"]
    )
    assert not list(knowledge.rglob("from-child.md"))
    note = {"name": "upkeep_apply", "arguments": {}}
    answered = run_server(server, harnesses.work, note).stdout.splitlines()
    result = json.loads(answered[-1])["result"]
    assert result["isError"], result
    assert "is refused: this neosian server is read-only" in json.dumps(result)


def test_the_childs_server_opens_exactly_the_parents_selection(
    binary: Binary, harnesses: Harnesses
) -> None:
    """X7c Y4: a profile whose mounts changed since the parent's server
    started refuses the next child, and the registered server itself
    refuses to open the changed selection."""
    bound_profile(binary, harnesses.work)
    session = Session(binary, env(harnesses))
    assert start(session, "probe", mode="read-only")["state"] == "finished"
    [server] = turns(harnesses)[-1]["mcp"]
    assert run_server(server, harnesses.work).returncode == 0
    install(binary, PROFILE.replace('"workspace:portable"', '"workspace:moved"'))
    refused = run_server(server, harnesses.work)
    assert refused.returncode == 2, refused
    assert "names other stores, mounts or history" in refused.stderr
    again = session.call("harness", command="start", agent="vibe", prompt="x")
    session.close()
    assert again[0] and "names other stores, mounts or history" in again[1], again


def test_a_pinned_root_is_served_in_a_directory_bound_to_a_profile(
    binary: Binary, harnesses: Harnesses
) -> None:
    """X7c Y4: the parent stores in its home; the child works in a
    directory bound to a profile. Its server keeps the parent's root and
    finds no profile there."""
    parent = binary.directory / "parent"
    parent.mkdir()
    harnesses.enable(directories=[harnesses.work, parent])
    bound_profile(binary, harnesses.work)
    session = Session(binary, env(harnesses), cwd=parent)
    child = session.harness(
        command="start",
        agent="vibe",
        prompt="probe",
        mode="read-only",
        directory=str(harnesses.work),
    )
    finished(session, child["child"])
    session.close()
    [run] = turns(harnesses)
    [server] = run["mcp"]
    assert "--root" in server["args"] and "--profile" not in server["args"]
    assert "search_memory" in run["served"]["tools"], run["served"]


def test_an_executable_path_with_a_space_and_a_quote_is_registered_whole(
    binary: Binary, harnesses: Harnesses
) -> None:
    """X7c Y3: Vibe splits a string command as a POSIX shell would, so the
    registration quotes it as the ordinary installer does."""
    folder = binary.directory / "my tools's"
    folder.mkdir()
    linked = folder / "neosian"
    try:
        os.link(binary.executable, linked)
    except OSError:
        shutil.copy2(binary.executable, linked)
    moved = Binary(linked, binary.directory)
    session = Session(moved, env(harnesses))
    assert start(session, "probe", mode="read-only")["state"] == "finished"
    session.close()
    [run] = turns(harnesses)
    [server] = run["mcp"]
    assert shlex_split(server["command"]) == [str(linked.resolve())]
    assert "search_memory" in run["served"]["tools"], run["served"]
