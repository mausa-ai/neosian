"""A host with remote control, and the page of the person who uses it."""

from __future__ import annotations

import hashlib
import json
import os
import subprocess
import threading
import time
import uuid
from collections.abc import Iterator
from contextlib import contextmanager
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.ciphers.aead import AESGCM

from tests.contract.chat_crypto import Part, b64, joined, labelled
from tests.contract.chat_support import ChatHost, login
from tests.contract.support import Binary
from tests.contract.test_machine_login import TRUST, host_server

DEVICE = "device-id"
PIECE = 1024 * 1024


def public(key: Ed25519PrivateKey) -> str:
    return b64(key.public_key().public_bytes_raw())


def signed(key: Ed25519PrivateKey, what: str, *parts: Part) -> str:
    return b64(key.sign(joined(f"neosian remote 1 {what}", *parts)))


@dataclass
class Keys:
    """What the person's passkey makes, and the key of the browser they sit at."""

    account: str
    signer: Ed25519PrivateKey = field(default_factory=Ed25519PrivateKey.generate)
    browser: Ed25519PrivateKey = field(default_factory=Ed25519PrivateKey.generate)

    def by(self, since: int | None = None) -> dict[str, Any]:
        """This browser may write, says the passkey."""
        since = int(time.time()) if since is None else since
        key = public(self.browser)
        sign = signed(self.signer, "pass", self.account, key, since)
        return {"key": key, "since": since, "sign": sign}

    def yes(self, number: str, at: int | None = None) -> dict[str, Any]:
        """Turned on in the web app."""
        at = int(time.time()) if at is None else at
        sign = signed(self.signer, "on", self.account, DEVICE, number, at)
        return {"type": "on", "at": at, "sign": sign}


@dataclass
class RemoteHost(ChatHost):
    offers: bool = True
    # What the person does with the switch on the page that they approve on. None is
    # a page from before there was one.
    wants: bool | None = True
    # How the switch of the computer stands, as it said last.
    here: dict[str, Any] | None = None
    # The person used it in the web app since then.
    since: bool | None = None
    # Encrypted pieces of files that the page gave, and whether they are handed out yet.
    files: dict[str, bytes] = field(default_factory=dict)
    hands_out: threading.Event = field(default_factory=threading.Event)

    def __post_init__(self) -> None:
        super().__post_init__()
        self.keys = Keys(self.account)
        self.hands_out.set()

    def hands_over(self, *once: str) -> dict[str, Any] | None:
        if not once or self.wants is None:
            return None
        signer = public(self.keys.signer)
        return {"once": once[0], "signer": signer, "passkey": "cA", "on": self.wants}

    def reply(
        self,
        path: str,
        token: str | None,
        tag: str | None,
        data: dict[str, Any],
        capabilities: str | None = None,
    ) -> tuple[int, dict[str, Any]]:
        if path.startswith("/remote/files/"):
            return self.piece(path.rpartition("/")[2], token)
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
        assert self.seen[-1][0] == "PUT"
        assert set(data) == {"signer", "passkey", "number", "on"}
        # Whoever used it last counts, and a new number is the computer's.
        if self.here is None or self.here["number"] != data["number"]:
            self.here, self.since = data, None
        return 200, {"on": data["on"] if self.since is None else self.since}

    def piece(self, name: str, token: str | None) -> tuple[int, dict[str, Any]]:
        if token not in {f"Bearer {value}" for value in self.tokens}:
            return 401, {"code": "authentication_required"}
        if name not in self.files:
            return 404, {"code": "remote_file_not_found", "message": "gone"}
        if self.seen[-1][0] == "DELETE":
            del self.files[name]
            return 204, {}
        assert self.hands_out.wait(30)
        return 200, {"raw": self.files[name]}

    def takes(self, name: str, data: bytes, **other: Any) -> dict[str, Any]:
        """The page gives a file: what the prompt says of it. ``other`` may hold what is
        wrong with it."""
        key, pieces = os.urandom(32), []
        for start in range(0, len(data), PIECE):
            piece = str(uuid.uuid4())
            place = labelled("given", other.get("account", self.account), piece)
            nonce = bytes(4) + (start // PIECE).to_bytes(8, "big")
            plain = data[start : start + PIECE]
            self.files[piece] = AESGCM(key).encrypt(nonce, plain, place)
            pieces.append(piece)
        digest = b64(hashlib.sha256(data).digest())
        told = {"name": name, "bytes": len(data), "key": b64(key), "sha256": digest}
        return {**told, "pieces": pieces, **other.get("told", {})}


@contextmanager
def remote_host() -> Iterator[RemoteHost]:
    host = RemoteHost()
    with host_server(host):
        yield host


def signed_in(
    binary: Binary, host: RemoteHost, env: dict[str, str] = TRUST
) -> dict[str, Any]:
    """Sign in as the person does who approves it in their browser: the report."""
    return login(binary, host, host.allow, env)[-1]


def switch(binary: Binary) -> Path:
    """This computer's own switch."""
    return binary.home / "login/remote.toml"


class Session:
    """The plugin of one open session, and the process it started."""

    def __init__(self, process: subprocess.Popen[str], host: RemoteHost) -> None:
        self.process = process
        self.host = host
        self.here: dict[str, Any] = {}
        self.run = ""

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

    def stands(self) -> dict[str, Any]:
        """The computer says how its switch stands."""
        while (found := self.told())["type"] != "here":
            pass
        self.here = found
        return found

    def opened(self) -> dict[str, Any]:
        """It is on, so the session is on the list."""
        assert self.stands()["on"] is True
        hello = self.told()
        assert hello["type"] == "hello"
        self.run = hello["run"]
        self.page(type="ready")
        return hello

    def ready(self) -> dict[str, Any]:
        hello = self.opened()
        assert self.line()["event"] == "ready"
        return hello

    def events(self) -> dict[str, Any]:
        """What the page is given next, past what the list shows."""
        while True:
            found = self.told()
            if found["type"] == "events":
                return found

    def page(self, **frame: Any) -> None:
        self.host.tell.put(frame)

    def visit(
        self, run: str | None, after: int, watch: str = "w", **other: Any
    ) -> dict[str, Any]:
        """A page that reads along. ``other`` may hold what it signs instead."""
        keys, at = other.get("keys", self.host.keys), other.get("at", int(time.time()))
        parts = (keys.account, DEVICE, self.here["session"], other.get("of", watch), at)
        sign = signed(keys.browser, "follow", *parts)
        frame = {"type": "read", "watch": watch, "run": run, "after": after}
        return {**frame, "at": at, "sign": sign, "by": other.get("by", keys.by())}

    def look(self, of: str = DEVICE, **other: Any) -> dict[str, Any]:
        """A page that shows the list of the person's agents."""
        keys, at = other.get("keys", self.host.keys), other.get("at", int(time.time()))
        sign = signed(keys.browser, "look", keys.account, of, at)
        return {"type": "look", "at": at, "sign": sign, "by": keys.by()}

    def stood(self, state: str) -> dict[str, Any]:
        """What the list shows next, when the agent is at ``state``."""
        while True:
            found = self.told()
            if found["type"] == "state" and found["state"] == state:
                return found

    def read(self, run: str | None, after: int, watch: str = "w") -> dict[str, Any]:
        self.page(**self.visit(run, after, watch))
        return self.events()

    def sees(self, picture: str, size: str = "small", **other: Any) -> str:
        """What a page gets of a picture that an event named: the text of all parts."""
        run = other.pop("run", self.run)
        visit = self.visit(None, 0, **other)
        signs = {key: visit[key] for key in ("watch", "at", "sign", "by")}
        self.page(type="see", run=run, picture=picture, size=size, **signs)
        parts: list[str] = []
        while True:
            found = self.told()
            if found["type"] != "seen":
                continue
            asked = (found["watch"], found["run"], found["picture"], found["size"])
            assert asked == (visit["watch"], run, picture, size)
            if found["parts"] == 0:
                return ""
            assert found["part"] == len(parts)
            assert 0 < len(found["data"]) <= 131_072
            parts.append(found["data"])
            if len(parts) == found["parts"]:
                return "".join(parts)

    def command(self, what: str, body: str = "", **other: Any) -> dict[str, Any]:
        """Something the person sends, signed by their browser."""
        keys, at = other.get("keys", self.host.keys), other.get("at", int(time.time()))
        name = other.get("name", str(uuid.uuid4()))
        session, run = other.get("session", self.here["session"]), self.run
        parts = (keys.account, DEVICE, session, other.get("run", run), name, body, at)
        frame = {"type": what, "id": name, "at": at, "by": other.get("by", keys.by())}
        if what != "stop":
            frame["body"] = body
        return {**frame, "sign": signed(keys.browser, what, *parts)}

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


def is_private(path: Path) -> bool:
    return os.name == "nt" or path.stat().st_mode & 0o777 == 0o600
