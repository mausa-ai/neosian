"""Vibe and Antigravity as their terminals behaved on 2027-01-01 (3.2.10 and 1.6.7): the
foot of the screen, what a key does, and the hooks of a folder that `--add-dir` names.
The program's own name says which of the two it is."""

from __future__ import annotations

import json
import os
import select
import shlex
import stat
import subprocess
import sys
import termios
import time
import tomllib
import tty
import uuid
from pathlib import Path
from typing import Any

RULE = "─" * 60
# Right after its question opens the real one takes no key.
GRACE = 0.5


def install(commands: Path, name: str) -> None:
    program = commands / name
    source = Path(__file__).resolve()
    program.write_text(
        f'#!/bin/sh\nexec "{sys.executable}" "{source}" {name} "$@"\n', "utf-8"
    )
    program.chmod(program.stat().st_mode | stat.S_IXUSR)


class Program:
    def __init__(self, kind: str, args: list[str]) -> None:
        self.kind = kind
        folders = [args[i + 1] for i, one in enumerate(args) if one == "--add-dir"]
        self.hooks: dict[str, str] = {}
        for folder in map(Path, folders):
            self.reads(folder)
        self.id = ""
        self.field = ""
        self.said: list[str] = []
        self.asks = ""
        self.since = 0.0
        self.steps = 0
        note = {
            "args": args,
            "pid": os.getpid(),
            "window": list(os.get_terminal_size()),
        }
        Path("program.json").write_text(json.dumps(note), "utf-8")

    def reads(self, folder: Path) -> None:
        if (folder / ".vibe/hooks.toml").exists() and self.kind == "vibe":
            text = (folder / ".vibe/hooks.toml").read_text("utf-8")
            for one in tomllib.loads(text)["hooks"]:
                self.hooks[one["type"]] = one["command"]
        if (folder / ".agents/hooks.json").exists() and self.kind == "agy":
            groups = json.loads((folder / ".agents/hooks.json").read_text("utf-8"))
            for name, entries in groups["neosian-remote"].items():
                entry = entries[0]
                self.hooks[name] = entry.get("hooks", [entry])[0]["command"]

    def tell(self, name: str, **rest: Any) -> None:
        if name not in self.hooks:
            return
        if self.kind == "vibe":
            of = {"hook_event_name": name, "session_id": self.id}
            more: dict[str, Any] = {"parent_session_id": None, "cwd": os.getcwd()}
        else:
            of = {"hookEventName": name, "conversationId": self.id}
            more = {
                "rootConversationId": self.id,
                "modelName": "gemini-4-neon",
                "transcriptPath": str(self.transcript()),
            }
        given = json.dumps({**of, **more, **rest})
        command = shlex.split(self.hooks[name])
        subprocess.run(command, input=given, text=True, check=True, timeout=10)

    def transcript(self) -> Path:
        brain = Path.home() / ".gemini/antigravity-cli/brain" / self.id
        return brain / ".system_generated/logs/transcript_full.jsonl"

    def draw(self) -> None:
        field = f"> {self.field}".replace("\n", "\n  ").split("\n")
        if self.kind == "vibe":
            foot = ["", RULE, *field, RULE, "/demo"]
            if self.asks:
                foot = [
                    "┌" + "─" * 30 + "┐",
                    "│ Allow Vibe to run this command? │",
                    f"│ {self.asks} │",
                    "│ │",
                    "│ 1. Allow once │",
                    "│ 2. Deny │",
                    "│ │",
                    "│ ↑↓/jk navigate  Enter select  Esc reject │",
                    "└" + "─" * 30 + "┘",
                    "/demo",
                ]
        else:
            foot = [RULE, *field, RULE, "? for shortcuts"]
            if self.asks:
                foot = [
                    RULE,
                    "Requesting permission for:",
                    f"   {self.asks}",
                    "Run this command?",
                    "> 1. Yes, run command",
                    "  2. No, cancel",
                    "  ↑/↓ navigate · tab amend",
                    "esc to cancel",
                ]
        rows = "\n".join([*self.said, *foot]).split("\n")
        sys.stdout.write("\x1b[2J\x1b[H" + "\r\n".join(rows))
        sys.stdout.flush()

    def starts(self) -> None:
        self.id = str(uuid.uuid4())
        if self.kind == "vibe":
            self.tell("session_start", model="mistral-5-0-flash", source="startup")

    def words(self, text: str) -> None:
        # No model answers at once.
        time.sleep(0.3)
        self.said.append(text)
        if self.kind == "vibe":
            self.tell("post_llm", response_text=text)
            return
        self.transcript().parent.mkdir(parents=True, exist_ok=True)
        step = {
            "step_index": self.steps,
            "type": "PLANNER_RESPONSE",
            "status": "DONE",
            "content": text,
        }
        with self.transcript().open("a", encoding="utf-8") as file:
            file.write(json.dumps(step) + "\n")
        self.steps += 1

    def call(self, name: str, **rest: Any) -> None:
        if self.kind == "vibe":
            given = {"command": self.asks}
            names = {"tool_name": "file_system.bash", "tool_call_id": "call_1"}
            self.tell(name, **names, tool_input=given, **rest)
            return
        args = {"CommandLine": self.asks}
        call = {"id": "call_1", "name": "run_command", "args": args}
        self.tell(name, toolCall=call, **rest)

    def enters(self) -> None:
        prompt, self.field = self.field.strip(), ""
        if prompt == "/clear":
            self.tell("session_end", reason="clear")
            self.said = []
            return self.starts()
        self.said.append(f"> {prompt}")
        if self.kind == "vibe":
            self.tell("pre_agent", input_kind="user", prompt=prompt)
        else:
            self.steps += 1
            first = {"invocationNum": 0, "initialNumSteps": self.steps}
            self.tell("PreInvocation", lastUserInput=prompt, **first)
        if prompt.startswith("run "):
            self.words("I run it.")
            self.asks = prompt.removeprefix("run ")
            self.call("pre_tool" if self.kind == "vibe" else "PreToolUse")
            self.since = time.monotonic()
            return None
        self.words(f"You said: {prompt}")
        return self.ends()

    def ends(self) -> None:
        if self.kind == "vibe":
            self.tell("post_agent")
        else:
            self.tell("Stop", fullyIdle=True, error="")

    def answers(self, key: str) -> None:
        if time.monotonic() - self.since < GRACE or key not in "12":
            return
        ok = key == "1"
        if self.kind == "vibe":
            status = "success" if ok else "failure"
            output = {"stdout": "it ran", "stderr": ""}
            self.call("post_tool", tool_status=status, tool_output=output)
        else:
            error = "" if ok else "User declined the tool call"
            self.call("PostToolUse", result="it ran", error=error)
        self.asks = ""
        self.words("Done." if ok else "Then not.")
        self.ends()

    def reads_keys(self, given: str) -> bool:
        """Whether it goes on."""
        while given:
            if given.startswith("\x1b[200~"):
                text, _, given = given[6:].partition("\x1b[201~")
                self.field += text
                continue
            key, given = given[0], given[1:]
            if key == "\x03":
                return False
            if self.asks:
                self.answers(key)
            elif key == "\r":
                self.enters()
            elif key == "\x15":
                self.field = ""
            else:
                self.field += key
        return True


def main() -> int:
    kind, *args = sys.argv[1:]
    before = termios.tcgetattr(0)
    tty.setraw(0)
    sys.stdout.write("\x1b[?2004h")
    program = Program(kind, args)
    program.starts()
    program.draw()
    try:
        goes_on = True
        while goes_on:
            select.select([0], [], [])
            given = os.read(0, 1 << 16).decode("utf-8")
            if not given:
                break
            goes_on = program.reads_keys(given)
            program.draw()
    finally:
        program.tell("session_end", reason="exit")
        sys.stdout.write("\x1b[?2004l\r\nGoodbye.\r\n")
        sys.stdout.flush()
        termios.tcsetattr(0, termios.TCSADRAIN, before)
    return 7


if __name__ == "__main__":
    raise SystemExit(main())
