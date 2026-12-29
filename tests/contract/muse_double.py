"""A Muse Code for `neosian remote muse`: its terminal, its list of sessions, and
the way into one.

It speaks what Muse Code 1.5.5 speaks, for one session with one turn that asks
before it runs a command of two steps. Every session is in one file.
"""

from __future__ import annotations

import json
import os
import select
import sys
import time
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[2]
HOME = Path(os.environ["HOME"])
SESSIONS = HOME / "sessions"


def install(folder: Path) -> Path:
    program = folder / "muse"
    program.write_text(
        f"#!{sys.executable}\nimport sys\nsys.path.insert(0, {str(ROOT)!r})\n"
        "from tests.contract.muse_double import main\nmain(sys.argv[1:])\n"
    )
    program.chmod(0o700)
    return program


def write(path: Path, value: Any) -> None:
    part = path.with_suffix(f".{os.getpid()}")
    part.write_text(json.dumps(value))
    part.rename(path)


def row(name: str, terminal: str, **more: Any) -> dict[str, Any]:
    about = {"workspaceLabel": "shop", "openedBy": "tui", "attachable": True}
    return {"sessionId": name, "terminal": terminal, **about, **more}


def rows() -> list[dict[str, Any]]:
    found: list[dict[str, Any]] = json.loads(SESSIONS.read_text())
    return found


def _list() -> None:
    before = None
    while not select.select([sys.stdin], [], [], 0.05)[0]:
        if (now := SESSIONS.read_text()) != before:
            before = now
            print(json.dumps({"sessions": json.loads(now)}), flush=True)


def _terminal(args: list[str]) -> None:
    window = os.environ["MUSE_EXPERIMENTAL_TUI_MSP_CLIENT"]
    write(SESSIONS, [*rows(), row("one", "mine")])
    write(HOME / "terminal", {"pid": os.getpid(), "args": args, "window": window})
    while not (HOME / "leave").exists():
        time.sleep(0.05)
    sys.exit(7)


class _Bridge:
    def __init__(self, name: str) -> None:
        self.name, self.step = name, 0

    def say(self, **message: Any) -> None:
        print(json.dumps({"jsonrpc": "2.0", **message}), flush=True)

    def tell(self, method: str, **params: Any) -> None:
        self.say(method=method, params={"sessionId": self.name, **params})

    def approval(self) -> dict[str, Any]:
        once = {"choiceId": f"yes-{self.step}", "decision": "approved", "scope": "once"}
        rule = {"choiceId": "ever", "decision": "approved", "scope": "localPersistent"}
        no = {"choiceId": "no", "decision": "abort", "scope": "once"}
        return {
            **{"approvalId": "a", "toolName": "bash", "rawArgs": "{}"},
            "subject": {"kind": "shell", "command": "touch x && ls"},
            "currentRequirementId": {"approvalId": "a", "sourceIndex": self.step},
            "availableChoices": [rule, once, no],
        }

    def hear(self, message: dict[str, Any]) -> None:
        method, params = message["method"], message.get("params", {})
        if method == "initialized":
            return
        self.say(id=message["id"], result=self.answer(method, params))
        if method == "turn/start":
            self.tell("turn/started", turnId="t1")
            text = params["input"][0]["text"]
            said = {"itemId": "u", "kind": "userMessage", "text": text}
            said["commandId"] = params["commandId"]
            self.tell("item/completed", item=said)
            self.tell("approval/requested", **self.approval())
        if method == "approval/decide" and self.step == 2:
            decided = {"approvalId": "a", "decidedByCommandId": params["commandId"]}
            self.tell("approval/resolved", **decided)
            words = {"itemId": "m", "kind": "agentMessage", "text": "Done."}
            self.tell("item/completed", item=words)
            self.tell("turn/completed", turnId="t1", terminal="completed")

    def answer(self, method: str, params: dict[str, Any]) -> dict[str, Any]:
        if method == "approval/decide":
            assert params["choiceId"] == f"yes-{self.step}", params
            assert params["requirementId"]["sourceIndex"] == self.step, params
            self.step += 1
            return {"terminal": self.step == 2}
        if method == "approval/listPending":
            asked = self.step < 2 and (HOME / "asked").exists()
            return {"approvals": [self.approval()] if asked else [], "userInputs": []}
        if method == "turn/start":
            (HOME / "asked").touch()
        if method == "session/read":
            each = {one["sessionId"]: one["terminal"] for one in rows()}
            mine = each[params["sessionId"]] == each[self.name]
            return {"session": {"status": "idle" if mine else "notLoaded"}}
        about = {"workspaceRoot": str(HOME / "shop"), "modelId": "spark"}
        return {"session": about, "history": {"items": []}, "skills": []}


def main(args: list[str]) -> None:
    if args[:1] == ["sessions"]:
        if (HOME / "fails").exists():
            sys.exit("error: unknown command")
        return _list()
    if args[:2] == ["attach", "--stdio"]:
        bridge = _Bridge(args[2])
        write(HOME / f"bridge-{args[2]}", {"pid": os.getpid()})
        for line in sys.stdin:
            bridge.hear(json.loads(line))
        return None
    return _terminal(args)
