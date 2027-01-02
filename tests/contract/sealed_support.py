"""A host with sealed logs, and what is in them for whoever has the keys.

The host keeps bodies in order and cannot open them. The reader beside it is made from
the design alone (DESIGN §40.60) and another library than the product's."""

from __future__ import annotations

import hashlib
import json
import time
import uuid
import zlib
from collections.abc import Iterator
from contextlib import contextmanager
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives.hashes import SHA256
from cryptography.hazmat.primitives.kdf.hkdf import HKDF

from tests.contract.chat_crypto import b64, joined, unb64
from tests.contract.chat_support import ChatHost
from tests.contract.profile_support import PREFIX, WORKSPACE
from tests.contract.support import Binary, Server, serve
from tests.contract.test_machine_login import host_server

# What the real host assigns: the same number in a project's scope and in the names of
# its conversations.
PROJECT = f"workspace:{WORKSPACE}"
ME = "user:22222222-3333-4444-8555-666666666666"

REFUSED = {
    "code": "full_encryption",
    "message": "This account has full encryption.",
    "details": {},
}


@dataclass
class Log:
    kind: str
    entries: list[dict[str, Any]] = field(default_factory=list)


@dataclass
class SealedHost(ChatHost):
    """Ada chose full encryption. Before that and after it `is_full` is false."""

    is_full: bool = True
    logs: dict[str, Log] = field(default_factory=dict)
    # An answer to give to everything about logs, such as 503.
    away: int | None = None
    why: str = ""
    # How many entries of a history one answer has at most, and how many seconds it takes.
    few: int = 1_000
    slow: float = 0
    # What it was told of reminders for the person.
    dates: dict[str, Any] = field(default_factory=dict)
    # The projects that it made, as (workspace, fingerprint) by its own names for them.
    made: dict[str, tuple[str, str | None]] = field(default_factory=dict)
    # What it can read, and answers from, while the account has Standard.
    store: Server | None = None

    def reply(
        self,
        path: str,
        token: str | None,
        tag: str | None,
        data: dict[str, Any],
        capabilities: str | None = None,
    ) -> tuple[int, dict[str, Any]]:
        if path.startswith("/logs"):
            self.calls.append((path, token, tag, data))
            if token not in {f"Bearer {value}" for value in self.tokens}:
                return 401, {"code": "authentication_required"}
            if self.away is not None:
                return self.away, {"code": self.why} if self.why else {}
            if not self.is_full:
                return 403, {"code": "no_full_encryption"}
            return self.log(path.split("/")[2:], data)
        if self.is_full and path.startswith("/state/") and "capabilities" not in path:
            self.calls.append((path, token, tag, data))
            return 403, {"error": REFUSED}
        is_asked = path.startswith("/state/v1/") and "capabilities" not in path
        if self.store is not None and is_asked:
            answered = self.store.request(path.removeprefix("/state"), data)
            return answered.status, answered.body
        if path == "/workspaces" and token in {f"Bearer {one}" for one in self.tokens}:
            self.calls.append((path, token, tag, data))
            return self.project(data["repository_key"])
        code, answer = super().reply(path, token, tag, data, capabilities)
        if path == "/state/v1/capabilities" and code == 200 and self.is_full:
            answer["encryption"] = "full"
        if path == "/machine" and code == 200 and self.is_full:
            answer["logs_endpoint"] = self.url + "/logs"
        if path == "/machine" and code == 200:
            for one in answer["profiles"].values():
                mine = {**one["mounts"][0], "scope": ME, "path": "me"}
                one["mounts"] = [mine, {**one["mounts"][0], "scope": PROJECT}]
                one["context"] = {"max_chars": 4096}
                one["history"] = {**one["history"], "scope": PROJECT, "prefix": PREFIX}
            self.assign(answer)
        return code, answer

    def project(self, key: str | None) -> tuple[int, dict[str, Any]]:
        for name, (_, known) in self.made.items():
            if key is not None and key == known:
                return 200, {"profile": name}
        name = f"project-{len(self.made) + 1}" if self.made else "project"
        self.made[name] = (str(uuid.uuid4()), key)
        return 201, {"profile": name}

    def assign(self, answer: dict[str, Any]) -> None:
        """Each of them sees the others, as the real host does it."""
        like = answer["profiles"]["personal"]
        mine, project = like["mounts"]
        for name, (workspace, key) in self.made.items():
            scope = f"workspace:{workspace}"
            others = [
                {**project, "scope": f"workspace:{other}", "path": path, "access": "ro"}
                for path, (other, _) in self.made.items()
                if path != name
            ]
            for other in others:
                other["path"] = other["path"].replace("project", "ws-project", 1)
            answer["profiles"][name] = {
                **like,
                "workspace_id": workspace,
                "name": "Project",
                "mounts": [mine, {**project, "scope": scope}, *others],
                "history": {
                    **like["history"],
                    "scope": scope,
                    "prefix": f"w-{workspace.replace('-', '')}-",
                },
            }
            if key is not None:
                answer["repositories"] = [
                    *answer["repositories"],
                    {"key": key, "profile": name},
                ]

    def log(self, parts: list[str], data: dict[str, Any]) -> tuple[int, Any]:
        if not parts and not data:
            shown = [
                {"id": name, "kind": log.kind, "last": len(log.entries), "bytes": 0}
                for name, log in self.logs.items()
            ]
            return 200, shown
        if not parts:
            uuid.UUID(data["id"])
            kinds = [log.kind for log in self.logs.values()]
            if data["id"] in self.logs or data["kind"] == "index" and "index" in kinds:
                return 409, {"code": "log_taken"}
            self.logs[data["id"]] = Log(data["kind"])
            return 201, {"id": data["id"]}
        if parts == ["news"]:
            return 200, [self.news(**one) for one in data["logs"]]
        if parts[0] not in self.logs:
            return 404, {"code": "log_not_found"}
        if len(parts) == 1:
            del self.logs[parts[0]]
            return 204, {}
        return self.added(self.logs[parts[0]].entries, **data)

    def news(self, id: str, after: int) -> dict[str, Any]:
        log = self.logs.get(id, Log(""))
        last, entries = len(log.entries), log.entries[after:]
        if log.kind == "history":
            time.sleep(self.slow)
            entries = entries[: self.few]
        return {"id": id, "last": last, "entries": entries}

    def added(
        self,
        there: list[dict[str, Any]],
        after: int,
        generation: int,
        entries: list[dict[str, str]],
        instead: list[dict[str, Any]] | None = None,
        reminders: dict[str, Any] | None = None,
    ) -> tuple[int, Any]:
        if generation != len(self.ada.seeds):
            return 409, {"code": "log_keys_changed"}
        if after != len(there):
            return 409, {"code": "log_moved", "details": {"last": len(there)}}
        for one in instead or []:
            there[one["number"] - 1]["body"] = one["body"]
        self.dates |= reminders or {}
        for one in entries:
            sealed = b64(hashlib.sha256(unb64(one["body"])).digest())
            there.append({**one, "number": len(there) + 1, "hash": sealed})
        return 200, {"first": after + 1}

    def opened(self, name: str, keys: dict[int, bytes]) -> list[dict[str, Any]]:
        """What a log says to somebody with these keys."""
        kind, said, before = self.logs[name].kind, [], None
        for entry in self.logs[name].entries:
            body = unb64(entry["body"])
            number = int.from_bytes(body[:4], "big")
            place = (self.account, name, number, entry["id"], entry["number"])
            aad = joined("neosian log 1 " + kind, *place)
            plain = AESGCM(keys[number]).decrypt(body[4:16], body[16:], aad)
            size = int.from_bytes(plain[:4], "big")
            text = json.loads(zlib.decompress(plain[4 : 4 + size], wbits=-15))
            assert text.pop("before", None) == before
            before = entry["hash"]
            said.append(text)
        return said

    def index(self) -> list[dict[str, Any]]:
        name = next(name for name, log in self.logs.items() if log.kind == "index")
        info = b"neosian log 1 index"
        seeds = enumerate(self.ada.seeds, 1)
        keys = {at: HKDF(SHA256(), 32, None, info).derive(seed) for at, seed in seeds}
        return self.opened(name, keys)

    def says(self, kind: str) -> list[dict[str, Any]]:
        """Everything in the logs of this kind, as the person could read it."""
        keys: dict[str, dict[int, bytes]] = {}
        for entry in self.index():
            if entry["do"] == "key":
                keys.setdefault(entry["log"], {})[entry["number"]] = unb64(entry["key"])
        logs = [name for name, log in self.logs.items() if log.kind == kind]
        return [said for name in logs for said in self.opened(name, keys[name])]

    def holds(self, *words: str) -> bool:
        """Whether one of the words is readable in anything that the host was sent."""
        kept = json.dumps([self.calls, [log.entries for log in self.logs.values()]])
        bodies = [
            unb64(entry["body"]) for log in self.logs.values() for entry in log.entries
        ]
        found = [
            word in kept or any(word.encode() in body for body in bodies)
            for word in words
        ]
        return any(found)


@contextmanager
def turned_off(host: SealedHost, binary: Binary, home: Path) -> Iterator[None]:
    """Ada's browser brought everything back to Standard, and the logs are deleted."""
    home.mkdir()
    kept = Binary(binary.executable, home)
    (kept.home / "memory").mkdir(parents=True)
    enabled = kept.run("records", "enable", "--root", str(kept.home))
    assert enabled.returncode == 0, enabled.stderr
    with serve(kept) as store:
        host.store, host.away, host.logs = store, None, {}
        host.is_full, host.etag = False, '"2"'
        yield
        host.store = None


@contextmanager
def sealed_host() -> Iterator[SealedHost]:
    host = SealedHost()
    with host_server(host):
        yield host
