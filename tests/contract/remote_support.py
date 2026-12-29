"""A host with remote control, and the page of the person who uses it."""

from __future__ import annotations

import json
import subprocess
from collections.abc import Iterator
from contextlib import contextmanager
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from tests.contract.chat_support import ChatHost
from tests.contract.support import Binary
from tests.contract.test_machine_login import TRUST, host_server


@dataclass
class RemoteHost(ChatHost):
    offers: bool = True
    state: str = "off"
    code: str | None = None
    codes: list[str] = field(default_factory=lambda: ["4821", "0017"])
    # What the person does once the computer has asked: a new state.
    person: str | None = None

    def reply(
        self,
        path: str,
        token: str | None,
        tag: str | None,
        data: dict[str, Any],
        capabilities: str | None = None,
    ) -> tuple[int, dict[str, Any]]:
        if path != "/remote/machine":
            code, answer = super().reply(path, token, tag, data, capabilities)
            if path == "/host" and self.offers:
                answer["remote_endpoint"] = self.url + "/remote"
                answer["remote_uri"] = self.url + "/page"
            return code, answer
        self.calls.append((path, token, tag, data))
        if token not in {f"Bearer {value}" for value in self.tokens}:
            return 401, {"code": "authentication_required"}
        if self.plan == "messages":
            return 403, {"code": "remote_not_included", "message": "no"}
        method = self.seen[-1][0]
        if method == "PUT" and self.state != "allowed":
            self.state, self.code = "asked", self.codes.pop(0)
        elif method == "DELETE":
            self.state = "off"
            return 204, {}
        elif method == "GET" and self.state == "asked" and self.person:
            self.state = self.person
        return 200, {
            "state": self.state,
            "code": self.code if self.state == "asked" else None,
        }


@contextmanager
def remote_host() -> Iterator[RemoteHost]:
    host = RemoteHost()
    with host_server(host):
        yield host


def switch(binary: Binary) -> Path:
    """This computer's own switch: there while remote control is on here."""
    return binary.home / "login/remote.toml"


class Session:
    """The plugin of one open session, and the process it started."""

    def __init__(self, process: subprocess.Popen[str], host: RemoteHost) -> None:
        self.process = process
        self.host = host

    def line(self) -> dict[str, Any]:
        assert self.process.stdout is not None
        text = self.process.stdout.readline()
        assert text, "it ended"
        value: dict[str, Any] = json.loads(text)
        return value

    def does(self, *events: dict[str, Any] | str) -> None:
        assert self.process.stdin is not None
        for event in events:
            text = event if isinstance(event, str) else json.dumps(event)
            self.process.stdin.write(text + "\n")
        self.process.stdin.flush()

    def told(self) -> dict[str, Any]:
        """What the host heard next."""
        found: dict[str, Any] = self.host.said.get(timeout=10)
        return found

    def events(self) -> dict[str, Any]:
        """What the page is given next, past what the list shows."""
        while True:
            found = self.told()
            if found["type"] == "events":
                return found

    def page(self, **frame: Any) -> None:
        self.host.tell.put(frame)

    def read(self, run: str | None, after: int, watch: str = "w") -> dict[str, Any]:
        self.page(type="read", watch=watch, run=run, after=after)
        return self.events()

    def end(self) -> int:
        assert self.process.stdin is not None
        self.process.stdin.close()
        return self.process.wait(10)


@contextmanager
def attached(
    binary: Binary, host: RemoteHost, *args: str, name: str = "native-1"
) -> Iterator[Session]:
    process = subprocess.Popen(
        [
            *(str(binary.executable), "remote", "attach"),
            *("--agent", "claude-code", "--session", name, *args),
        ],
        cwd=binary.directory,
        env={**binary.environment(), **TRUST},
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
        encoding="utf-8",
    )
    try:
        yield Session(process, host)
    finally:
        process.kill()
        process.wait()
