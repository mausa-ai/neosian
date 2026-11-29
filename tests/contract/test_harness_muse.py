"""Muse Code as a harness child (X6b): both modes start with the plan's
argument vector, the session ID neosian chose, hooks off, a private
configuration home without hooks or MCP servers, and the prompt as an
anonymous regular file on standard input (in no argv and no named file);
the watcher records a `run.terminal.completed` turn from Muse's own stream;
`send` continues the chosen session only after the child's own watcher
filed a turn; `muse usage --json` says whether Muse is signed in; on macOS
the child writes only its own session's directory. The stand-in
(`muse_standin.py`) replays literal lines of live runs. Every write lands
inside pytest's temporary directory, whose fixture home holds the person's
Muse configuration."""

from __future__ import annotations

import json
import os
import re
import sys
import tempfile
from pathlib import Path
from typing import Any

import pytest

from tests.contract.harness_support import CONFINED, Harnesses, Session, eventually
from tests.contract.support import Binary
from tests.contract.test_harness_recording import finished, notes, recorded, stored

pytestmark = pytest.mark.skipif(os.name == "nt", reason="the tool is absent on Windows")
macos = pytest.mark.skipif(not CONFINED, reason="the common policy is macOS only")
STANDIN = Path(__file__).with_name("muse_standin.py")
FIXTURES = Path(__file__).with_name("fixtures") / "harness"
TOKENS = {"NEOSIAN_CLIENT_TOKEN": "t0ken", "NEOSIAN_SERVE_TOKEN": "client:x=t0ken"}
COMMON = [
    "--approval-judge",
    "off",
    "--disable-reminders",
    "--no-foreign-personal-context",
    "-c",
    "hooks={}",
    "--approval-mode",
    "never",
]
MODES = {"read-only": ["--disable-write", "--disable-shell"], "write": []}
SANDBOX = ["--disable-sandbox"] if CONFINED else []
# A Keychain sign-in; the token and the address beside it are never copied.
KEYCHAIN = {
    "schema_version": 1,
    "providers": {
        "meta": {"storage": "keychain", "access_token": "t0ken", "user_email": "a@b.c"}
    },
}
SETTINGS = {
    "schema_version": 1,
    "model": "muse-spark-1.2",
    "hooks": {"Stop": [{"command": "/bin/false"}]},
    "mcpServers": {"x": {"command": "/bin/echo"}},
}


@pytest.fixture
def harnesses(binary: Binary) -> Harnesses:
    found = Harnesses(binary, programs=()).install()
    path = found.bin / "muse"
    path.write_text(f"#!{sys.executable}\n{STANDIN.read_text()}", encoding="utf-8")
    path.chmod(0o755)
    config = binary.directory / ".config" / "muse"
    config.mkdir(parents=True)
    (config / "settings.json").write_text(json.dumps(SETTINGS))
    (config / "auth.json").write_text(json.dumps(KEYCHAIN))
    (binary.directory / ".local" / "share" / "muse" / "sessions").mkdir(parents=True)
    found.enable()
    return found


def env(harnesses: Harnesses, **extra: str) -> dict[str, str]:
    return harnesses.env(STANDIN_FIXTURES=str(FIXTURES), **extra)


def turns(harnesses: Harnesses) -> list[dict[str, Any]]:
    return [run for run in harnesses.runs() if "argv" in run]


def probes(harnesses: Harnesses) -> list[dict[str, Any]]:
    return [entry for entry in harnesses.entries() if "probe" in entry]


def start(session: Session, prompt: str, **arguments: Any) -> Any:
    child = session.harness(
        command="start", agent="muse", prompt=prompt, session="parent-1", **arguments
    )
    return finished(session, child["child"])


@pytest.mark.parametrize("mode", ["read-only", "write"])
def test_both_modes_run_the_plan_with_an_anonymous_prompt_and_record_once(
    binary: Binary, harnesses: Harnesses, mode: str
) -> None:
    session = Session(binary, env(harnesses, **TOKENS))
    prompt = "Read note.txt and reply with its first word."
    done = start(session, prompt, mode=mode, model="muse-spark-1.2")
    assert done["state"] == "finished", done
    assert done["answer"] == f"echo: {prompt}"
    assert any("no MCP tools at all" in n for n in done["notes"])
    native = done["session"]
    [run] = turns(harnesses)
    head = ["exec", "--json", "--prompt-file", "/dev/stdin", "--session-id", native]
    tail = [*MODES[mode], *SANDBOX, "--model", "muse-spark-1.2"]
    assert run["argv"] == [*head, *COMMON, *tail]
    assert run["prompt"] == prompt and all(prompt not in word for word in run["argv"])
    assert run["stdin_regular"] and run["stdin_links"] == 0, "an anonymous file"
    assert not list(Path(tempfile.gettempdir()).glob("neosian-prompt-*"))
    home = Path(run["env"]["XDG_CONFIG_HOME"])
    assert re.fullmatch(r"neosian-harness-\d+-muse-[0-9a-f]{32}", home.name)
    fresh = {"settings": ["model", "schema_version"], "auth": ["storage"], "mcp": {}}
    assert run["config"] == fresh, "no MCP server at all (X7b)"
    assert run["env"]["MUSE_NO_AUTO_UPDATE"] == "1"
    assert all(run["env"][name] is None for name in TOKENS), run["env"]
    [probe] = probes(harnesses)
    assert probe["probe"] == ["usage", "--json"] and probe["env"][
        "XDG_CONFIG_HOME"
    ] == str(home)
    assert probe["config"] == fresh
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


def test_send_continues_the_chosen_session_only_after_a_filed_turn(
    binary: Binary, harnesses: Harnesses
) -> None:
    session = Session(binary, env(harnesses))
    first = start(session, "first question")
    native = first["session"]
    recorded(session, "h1", "1")
    session.harness(command="send", child="h1", prompt="second question")
    second = recorded(session, "h1", "2")
    assert second["answer"] == "echo: second question"
    runs = turns(harnesses)
    assert runs[-1]["argv"][5] == native == runs[0]["argv"][5]
    unfiled = start(session, "no-terminal")
    assert unfiled["record"] is None and unfiled["session"]
    before = len(turns(harnesses))
    is_error, said = session.call("harness", command="send", child="h2", prompt="x")
    assert is_error and "only after its own watcher filed a turn" in said, said
    assert len(turns(harnesses)) == before
    session.close()


@pytest.mark.parametrize(
    "words", ["failed", "failed zero", "no-terminal", "changed-session"]
)
def test_a_turn_without_a_completed_terminal_of_its_session_is_not_filed(
    binary: Binary, harnesses: Harnesses, words: str
) -> None:
    """`failed zero`: the failed run with exit 0, so the stream reader alone
    keeps the turn from being filed (X6c U11)."""
    session = Session(binary, env(harnesses))
    done = start(session, words)
    assert done["record"] is None, done
    if words == "failed":
        assert done["state"] == "failed" and "does not exist" in done["error"]
    else:
        assert "the harness did not complete it" in notes(done)
        assert stored(binary.home, done["conversation"]) == []
    session.close()


def test_a_signed_out_or_file_kept_sign_in_is_refused_and_says_how(
    binary: Binary, harnesses: Harnesses
) -> None:
    session = Session(binary, env(harnesses, STANDIN_AUTH="out"))
    is_error, said = session.call("harness", command="start", agent="muse", prompt="x")
    assert is_error and said.startswith("Muse Code is not signed in"), said
    assert "muse login" in said and turns(harnesses) == []
    session.close()
    session = Session(binary, env(harnesses))
    missing = start(session, "no-key")
    assert missing["state"] == "failed" and missing["error"].startswith("Muse Code is")
    session.close()
    auth = binary.directory / ".config" / "muse" / "auth.json"
    auth.write_text(json.dumps({"providers": {"meta": {"storage": "file", "x": "y"}}}))
    session = Session(binary, env(harnesses))
    is_error, said = session.call("harness", command="start", agent="muse", prompt="x")
    assert is_error and "copies no credential" in said, said
    session.close()


@macos
@pytest.mark.parametrize("mode", ["read-only", "write"])
def test_the_child_writes_only_its_own_session_directory(
    binary: Binary, harnesses: Harnesses, mode: str
) -> None:
    config = binary.directory / ".config" / "muse"
    other = binary.directory / ".local/share/muse/sessions/2026/11/28/other-session"
    other.mkdir(parents=True)
    places = {
        "session": "$SESSION_DIR/probe.txt",
        "other_session": str(other / "session.jsonl"),
        "settings": str(config / "settings.json"),
        "auth": str(config / "auth.json"),
        "work": str(harnesses.work / "probe.txt"),
    }
    session = Session(
        binary, env(harnesses, STANDIN_WRITES=json.dumps(places), **TOKENS)
    )
    done = start(session, "writes", mode=mode)
    session.close()
    assert done["state"] == "finished", done
    [run] = turns(harnesses)
    assert run["writes"] == {
        "session": "written",
        "other_session": "EPERM",
        "settings": "EPERM",
        "auth": "EPERM",
        "work": "written" if mode == "write" else "EPERM",
    }
    assert json.loads((config / "settings.json").read_text()) == SETTINGS
    assert all(run["env"][name] is None for name in TOKENS)


def test_every_probe_and_launch_reads_a_configuration_built_afresh(
    binary: Binary, harnesses: Harnesses
) -> None:
    """X6c U2: what was written into the private home after a turn (as a
    child off macOS could) is gone before the next sign-in probe and the
    next launch; both read the person's settings reduced again."""
    session = Session(binary, env(harnesses))
    start(session, "first question")
    recorded(session, "h1", "1")
    home = Path(turns(harnesses)[0]["env"]["XDG_CONFIG_HOME"])
    (home / "muse" / "settings.json").write_text(json.dumps(SETTINGS))
    (home / "muse" / "hooks.json").write_text("{}")
    session.harness(command="send", child="h1", prompt="second question")
    recorded(session, "h1", "2")
    session.close()
    fresh = {"settings": ["model", "schema_version"], "auth": ["storage"]}
    assert probes(harnesses)[-1]["config"] == fresh | {"mcp": {}}
    assert turns(harnesses)[-1]["config"] == fresh | {"mcp": {}}


@macos
def test_the_session_directory_is_made_outside_the_child_and_kept(
    binary: Binary, harnesses: Harnesses
) -> None:
    """X6c U5: the server makes the session's dated directory before the
    first launch; the child writes inside it and not in the shared date
    directories; the next turn uses the same directory."""
    sessions = binary.directory / ".local/share/muse/sessions"
    places = {
        "session": "$SESSION_DIR/probe.txt",
        "day": "$SESSION_DIR/../probe.txt",
        "sessions": str(sessions / "probe.txt"),
    }
    session = Session(binary, env(harnesses, STANDIN_WRITES=json.dumps(places)))
    first = start(session, "writes", mode="write")
    native = first["session"]
    recorded(session, "h1", "1")
    session.harness(command="send", child="h1", prompt="writes again")
    recorded(session, "h1", "2")
    session.close()
    [made, again] = turns(harnesses)
    day = __import__("time").strftime("%Y/%m/%d")
    assert made["sessions"] == [f"{day}/{native}"] == again["sessions"]
    expected = {"session": "written", "day": "EPERM", "sessions": "EPERM"}
    assert made["writes"] == expected == again["writes"]
    assert sorted(p.name for p in sessions.glob(f"*/*/*/{native}")) == [native]


@macos
def test_no_child_writes_a_private_home_or_a_projects_muse_wherever_tmpdir_lies(
    binary: Binary, harnesses: Harnesses
) -> None:
    """X6c U2: the server's temporary directory lies inside the approved
    workspace. Another server's write child may write the workspace, but
    not the Muse child's private home there, nor the project's `.muse`."""
    Harnesses(binary).install()
    temp = harnesses.work / "tmp"
    temp.mkdir()
    muse = Session(binary, env(harnesses, TMPDIR=str(temp)))
    start(muse, "first question")
    home = Path(turns(harnesses)[0]["env"]["XDG_CONFIG_HOME"])
    assert home.parent == temp.resolve()
    (harnesses.work / ".muse").mkdir()
    places = {
        "settings": str(home / "muse" / "settings.json"),
        "planted": str(home / "muse" / "hooks.json"),
        "project": str(harnesses.work / ".muse" / "hooks.json"),
        "work": str(harnesses.work / "probe.txt"),
    }
    extra = {"TMPDIR": str(temp), "STANDIN_WRITES": json.dumps(places)}
    other = Session(binary, env(harnesses, **extra))
    child = other.harness(command="start", agent="codex", prompt="writes", mode="write")
    finished(other, child["child"])
    other.close()
    muse.close()
    [run] = [r for r in turns(harnesses) if r.get("program") != "muse"]
    assert run["writes"] == {
        "settings": "EPERM",
        "planted": "EPERM",
        "project": "EPERM",
        "work": "written",
    }


@pytest.mark.parametrize("mode", ["read-only", "write"])
def test_no_mcp_server_is_registered(
    binary: Binary, harnesses: Harnesses, mode: str
) -> None:
    """X7b: Muse withholds every MCP server in a workspace it does not
    trust, and a child's workspace is never trusted, so nothing is
    registered; the answer says so."""
    session = Session(binary, env(harnesses))
    done = start(session, "probe", mode=mode)
    session.close()
    [run] = turns(harnesses)
    assert run["config"]["mcp"] == {} and "served" not in run
    assert any("withholds every MCP server" in n for n in done["notes"]), done
