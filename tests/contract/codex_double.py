"""A Codex for `neosian remote codex`: its server, and a terminal that waits.

It speaks what Codex 0.180 speaks on its socket, for one session with one turn
that asks before it runs a command.
"""

from __future__ import annotations

import base64
import hashlib
import json
import os
import re
import socket
import stat
import struct
import sys
import time
from pathlib import Path
from typing import Any

from tests.contract.chat_support import MAGIC, taken

ROOT = Path(__file__).resolve().parents[2]
HOME = Path(os.environ["HOME"])


def install(folder: Path) -> Path:
    program = folder / "codex"
    program.write_text(
        f"#!{sys.executable}\nimport sys\nsys.path.insert(0, {str(ROOT)!r})\n"
        "from tests.contract.codex_double import main\nmain(sys.argv[1:])\n"
    )
    program.chmod(0o700)
    return program


def _note(name: str, **values: Any) -> None:
    part = HOME / f"{name}.part"
    part.write_text(json.dumps({"pid": os.getpid(), **values}))
    part.rename(HOME / name)


def _terminal(args: list[str]) -> None:
    place = Path(args[1].removeprefix("unix://")).parent
    mode = stat.S_IMODE(place.stat().st_mode)
    _note("terminal", args=args, folder=str(place), mode=mode)
    while not (HOME / "leave").exists():
        time.sleep(0.05)
    sys.exit(7)


class _Server:
    def __init__(self, path: str) -> None:
        listener = socket.socket(socket.AF_UNIX)
        listener.bind(path)
        listener.listen()
        _note("server", window=os.environ["CODEX_INTERNAL_ORIGINATOR_OVERRIDE"])
        self.line, _ = listener.accept()
        self.heard = b""
        while b"\r\n\r\n" not in self.heard:
            self.heard += self.line.recv(4096)
        head, self.heard = self.heard.split(b"\r\n\r\n", 1)
        key = re.search(rb"(?i)sec-websocket-key: (\S+)", head)
        assert key
        proof = hashlib.sha1(key[1] + MAGIC.encode()).digest()
        self.line.sendall(
            b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n"
            b"Connection: Upgrade\r\nSec-WebSocket-Accept: "
            + base64.b64encode(proof)
            + b"\r\n\r\n"
        )

    def say(self, **message: Any) -> None:
        body = json.dumps(message).encode()
        self.line.sendall(struct.pack("!BBH", 0x81, 126, len(body)) + body)

    def tell(self, method: str, **params: Any) -> None:
        self.say(method=method, params={"threadId": "one", **params})

    def run(self) -> None:
        while True:
            while (frame := taken(self.heard)) is not None:
                opcode, body, self.heard = frame
                if opcode == 1:
                    self.hear(json.loads(body))
            piece = self.line.recv(65536)
            if not piece:
                time.sleep(60)  # The terminal is its client too.
            self.heard += piece

    def hear(self, message: dict[str, Any]) -> None:
        method = message.get("method")
        if method is None:
            words = json.dumps(message["result"])
            self.tell("item/agentMessage/delta", itemId="m", delta=words)
            turn = {"id": "t1", "status": "completed", "error": None}
            self.tell("turn/completed", turn=turn)
            return
        answers: dict[str, Any] = {
            "initialize": {},
            "thread/loaded/list": {"data": ["one"]},
            "thread/read": {"thread": {"cwd": str(HOME / "shop"), "source": "cli"}},
            "thread/resume": {"model": "luna", "thread": {"turns": []}},
            "turn/start": {"turn": {"id": "t1"}},
        }
        if "id" in message:
            self.say(id=message["id"], result=answers[method])
        if method != "turn/start":
            return
        self.tell("turn/started", turn={"id": "t1"})
        params = message["params"]
        said = {
            **{"type": "userMessage", "id": "u", "content": params["input"]},
            "clientId": params["clientUserMessageId"],
        }
        self.tell("item/started", item=said)
        asked = {"threadId": "one", "itemId": "i", "command": "/bin/sh -lc 'rm x'"}
        about = {**asked, "cwd": str(HOME / "shop")}
        ask = "item/commandExecution/requestApproval"
        self.say(id=5, method=ask, params=about)


def main(args: list[str]) -> None:
    if args[0] == "--remote":
        _terminal(args)
    assert args[:2] == ["app-server", "--listen"], args
    if (HOME / "fails").exists():
        sys.exit("starting\nerror: out of order\n")
    _Server(args[2].removeprefix("unix://")).run()
