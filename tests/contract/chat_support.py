"""A host with chats, and the person whose browser allows machines on it.

It keeps what the real host keeps: envelopes it cannot open. The people are
beside it, so a test can check what left the machine as the other side would.
"""

from __future__ import annotations

import base64
import hashlib
import json
import queue
import struct
import subprocess
import uuid
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from dataclasses import dataclass, field
from http.server import BaseHTTPRequestHandler
from typing import Any
from urllib.parse import parse_qs, urlsplit

from tests.contract.chat_crypto import Person
from tests.contract.profile_support import run
from tests.contract.support import Binary
from tests.contract.test_machine_login import TRUST, Host, host_server

AT = "2026-12-25T18:04:05.123456Z"
MAGIC = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"


@dataclass
class ChatHost(Host):
    ada: Person = field(default_factory=lambda: Person("Ada"))
    bo: Person = field(default_factory=lambda: Person("Bo"))
    set_up: bool = True
    plan: str | None = None
    sealed: dict[str, str] = field(default_factory=dict)
    # What stood in each machine's link, which the host does not see.
    proofs: dict[str, str] = field(default_factory=dict)
    chats: dict[str, dict[str, Any]] = field(default_factory=dict)
    reads: list[tuple[str, int, str | None]] = field(default_factory=list)
    # Answers to give instead, once each: (path prefix, status, code).
    refuse: list[tuple[str, int, str]] = field(default_factory=list)
    # The recorded turns of each conversation by draft, once it takes some.
    turns: dict[str, dict[str, dict[str, Any]]] | None = None
    # What the profile records instead.
    policy: dict[str, Any] = field(default_factory=dict)
    # Requests to apply and then drop the connection on, by path prefix.
    lose: list[str] = field(default_factory=list)
    state_of_bo: str = "active"
    # When the last message of every chat came.
    last_at: str = AT
    published: list[dict[str, Any]] | None = None
    sessions: list[dict[str, Any]] = field(default_factory=list)
    # The person's agent cards: ID, sealed card and version.
    cards: dict[str, dict[str, Any]] = field(default_factory=dict)
    # Numbers of messages that came from a browser, by chat.
    by_person: dict[str, set[int]] = field(default_factory=dict)
    # Where the questions are, by chat and number, as the host keeps them.
    questions: dict[tuple[str, int], dict[str, Any]] = field(default_factory=dict)
    sides: dict[tuple[str, int], Any] = field(default_factory=dict)
    # Encrypted pictures by chat and ID, and where each session shows its person some.
    pictures: dict[tuple[str, str], bytes] = field(default_factory=dict)
    pages: dict[str, str] = field(default_factory=dict)
    # What the answer to a message says of the person's own agents.
    heard: list[dict[str, Any]] = field(default_factory=list)
    # How the chats were asked for, each time.
    looks: queue.Queue[str] = field(default_factory=queue.Queue)
    # The listening connection: what it said, and what to tell it.
    said: queue.Queue[dict[str, Any]] = field(default_factory=queue.Queue)
    tell: queue.Queue[dict[str, Any] | tuple[int, str]] = field(
        default_factory=queue.Queue
    )
    handshake: int = 101

    def __post_init__(self) -> None:
        self.account = self.ada.account
        # `test_machine_login.py` covers the waits before an approval.
        self.polls = 2

    def allow(self, link: str) -> str:
        """The person opens the link and their browser seals the keyring."""
        page, fragment = link.split("#k=")
        assert page.startswith(self.url)
        public, proof, *once = fragment.split(".")
        self.proofs[public] = proof
        remote = self.hands_over(*once)
        self.sealed[public] = self.ada.keyring(public, proof, remote)
        return public

    def hands_over(self, *once: str) -> dict[str, Any] | None:
        """What the browser gives beside the keys: nothing, on a host without it."""

    def open(self, title: str, *texts: str, own: bool = False, unread: int = 0) -> str:
        """A chat Bo started, or one between Ada's own agents."""
        chat = str(uuid.uuid4())
        writer = self.ada if own else self.bo
        members = [self.ada] if own else [self.bo, self.ada]
        self.chats[chat] = {
            "contact": None if own else self.bo.account,
            "messages": [writer.write(members, chat, title, "title")],
            "unread": unread,
        }
        for text in texts:
            self.add(chat, writer.write(members, chat, text, agent="codex"))
        return chat

    def add(self, chat: str, envelope: dict[str, Any]) -> int:
        messages: list[dict[str, Any]] = self.chats[chat]["messages"]
        messages.append(envelope)
        return len(messages)

    def stored(self, chat: str, seq: int) -> dict[str, Any]:
        envelope = self.chats[chat]["messages"][seq - 1]
        return {
            "seq": seq,
            "created_at": AT,
            "account_id": envelope["from"],
            "envelope": envelope,
            "unread": seq in self.unread(chat),
            "by_person": seq in self.by_person.get(chat, set()),
        }

    def unread(self, chat: str) -> range:
        """The last messages of a chat, as many as are not read."""
        kept = self.chats[chat]
        last = len(kept["messages"])
        return range(last - kept["unread"] + 1, last + 1)

    def row(self, chat: str, agent: str | None = None) -> dict[str, Any]:
        """As one agent sees it: what is for another is not unread."""
        kept = self.chats[chat]
        mine = kept.get("only") in (None, agent)
        titles = [
            number + 1
            for number, envelope in enumerate(kept["messages"])
            if envelope["kind"] == "title"
        ]
        return {
            "id": chat,
            "contact_id": kept["contact"],
            "created_at": AT,
            "last_at": self.last_at,
            "last_seq": len(kept["messages"]),
            "unread": kept["unread"] if mine else 0,
            "first_unread": min(self.unread(chat), default=None) if mine else None,
            "called": bool(kept.get("called")),
            "kind": "session" if chat in self.pages.values() else "chat",
            "title": self.stored(chat, titles[-1]),
        }

    def has_row(self, chat: str, session: str | None) -> bool:
        """The page of a session is in its own list alone, while an answer waits."""
        if chat not in self.pages.values():
            return True
        return self.pages.get(session or "") == chat and self.chats[chat]["unread"] > 0

    def reply(
        self,
        path: str,
        token: str | None,
        tag: str | None,
        data: dict[str, Any],
        capabilities: str | None = None,
    ) -> tuple[int, dict[str, Any]]:
        if self.turns is not None and path.endswith("/conversation/write_records"):
            return self.wrote(self.turns, data)
        if not path.startswith("/chat/"):
            code, answer = super().reply(path, token, tag, data, capabilities)
            if path == "/host":
                answer["chat_endpoint"] = self.url + "/chat"
                answer["chat_connect_uri"] = self.url + "/approve"
            if path == "/machine" and code == 200:
                for one in answer["profiles"].values():
                    one["capture"] |= self.policy
            if path == "/machine" and code == 200 and self.plan:
                for key in ("default_profile", "device"):
                    answer.pop(key)
                answer |= {"plan": self.plan, "profiles": {}}
            return code, answer
        self.calls.append((path, token, tag, data))
        if token not in {f"Bearer {value}" for value in self.tokens}:
            return 401, {"code": "authentication_required"}
        for at, (prefix, status, name) in enumerate(self.refuse):
            if path.startswith(prefix):
                del self.refuse[at]
                return status, {"code": name, "message": "no"}
        code, answer = self.chat(urlsplit(path), data)
        for prefix in self.lose:
            if path.startswith(prefix):
                self.lose.remove(prefix)
                raise ConnectionAbortedError("the answer is lost")
        return code, answer

    def wrote(
        self, turns: dict[str, dict[str, dict[str, Any]]], data: dict[str, Any]
    ) -> tuple[int, dict[str, Any]]:
        """A turn comes in one request here, after one that asks whether it is there."""
        for at, (prefix, status, name) in enumerate(self.refuse):
            if prefix == "turn" and data["records"]:
                del self.refuse[at]
                error = {"code": name, "message": "no", "details": {}}
                return status, {"error": error}
        draft, there = data["draft"], turns.setdefault(data["conversation_id"], {})
        if data.get("seal") and draft not in there:
            there[draft] = {
                "turn": len(there) + 1,
                "created_at": AT,
                "actor": data.get("actor"),
                "redacted": False,
                "records": len(data["records"]),
                "bytes": sum(len(one["text"].encode()) for one in data["records"]),
            }
        turn = there.get(draft)
        return 200, {
            "draft": draft,
            "state": "sealed" if turn else "none",
            "next_seq": turn["records"] if turn else 0,
            "turn": turn,
            "stored_bytes": 0,
            "freed_bytes": 0,
        }

    def chat(self, path: Any, data: dict[str, Any]) -> tuple[int, dict[str, Any]]:
        query = {key: values[0] for key, values in parse_qs(path.query).items()}
        parts = path.path.split("/")[2:]
        if parts == ["machine"]:
            return 200, {
                "account_id": self.ada.account,
                "plan": self.plan or "standard",
                "ready": self.set_up,
                "bundle": self.ada.bundle() if self.set_up else None,
                "sealed": self.sealed.get(data["public_key"]),
            }
        if parts == ["contacts"]:
            contact = {
                "id": self.bo.account,
                "card": self.ada.card(self.bo),
                "state": self.state_of_bo,
                "receiving": self.state_of_bo == "active",
                "bundles": self.published or self.bo.bundles(),
                "rules": {"wake": True},
                "since": AT,
            }
            return 200, {"contacts": [contact]}
        if parts == ["cards"]:
            return 200, {"cards": list(self.cards.values())}
        if parts[0] == "cards" and data:
            held = self.cards.get(parts[1], {"version": 0})
            if held["version"] != data["replaces"]:
                return 409, {"code": "chat_card_changed", "message": "no"}
            saved = {"id": parts[1], "card": data["card"], "created_at": AT}
            saved |= {"version": held["version"] + 1, "updated_at": AT}
            self.cards[parts[1]] = saved
            return 200, saved
        if parts[0] == "cards":
            self.cards.pop(parts[1], None)
            return 204, {}
        if parts == ["sessions"]:
            return 200, {"sessions": self.sessions}
        if parts == ["questions"]:
            return 200, self.open_questions(query)
        if parts == ["shown"]:
            place = self.pages.get(query["of"])
            return 200, {"chat": self.row(place) if place else None}
        if parts == ["chats"] and data.get("kind") == "session":
            assert set(data) == {"id", "kind", "session", "title"}
            if data["session"] in self.pages:
                return 409, {"code": "chat_shown_exists", "message": "no"}
            self.pages[data["session"]] = data["id"]
            kept_page: dict[str, Any] = {
                "contact": None,
                "messages": [data["title"]],
                "unread": 0,
            }
            self.chats[data["id"]] = kept_page
            return 201, self.row(data["id"])
        if parts == ["chats"] and data:
            messages = [data["title"], data["message"]]
            self.chats[data["id"]] = {
                "contact": data["contact_id"],
                "messages": messages,
                "unread": 0,
                **{key: data.get(key) for key in ("to", "wake", "session", "card")},
            }
            return 201, self.row(data["id"])
        if parts == ["chats"]:
            self.looks.put(path.query)
            only = query.get("contact_id")
            rows = [
                self.row(chat, query.get("agent"))
                for chat, kept in self.chats.items()
                if only in (None, kept["contact"])
                and self.has_row(chat, query.get("session"))
            ]
            limit = int(query["limit"])
            return 200, {"chats": rows[:limit], "next": AT if rows[limit:] else None}
        kept = self.chats.get(parts[1])
        if kept is None:
            return 404, {"code": "chat_not_found", "message": "No such chat"}
        if parts[2:3] == ["questions"]:
            return self.question(parts[1], parts[3:], query)
        if parts[2:3] == ["pictures"]:
            one = (parts[1], parts[3])
            if data:
                assert self.pictures.setdefault(one, data["raw"]) == data["raw"]
                return 204, {}
            if one not in self.pictures:
                return 404, {"code": "chat_picture_not_found", "message": "gone"}
            return 200, {"raw": self.pictures[one]}
        if parts[2:] == ["messages"] and data:
            assert all(
                (parts[1], one) in self.pictures for one in data.get("pictures", [])
            )
            ids = [envelope["id"] for envelope in kept["messages"]]
            envelope = data["envelope"]
            if envelope["id"] in ids:
                return 201, self.stored(parts[1], ids.index(envelope["id"]) + 1)
            asked = self.questions.get((parts[1], data.get("answers", 0)))
            if data.get("answers") and asked is None:
                return 404, {"code": "chat_question_not_found", "message": "no"}
            on_page = parts[1] in self.pages.values()
            if asked and not (
                on_page or self.side((parts[1], data["answers"]), data)[1]
            ):
                return 422, {"code": "validation_error", "message": "not yours"}
            kept_open = ("open", "answered") if on_page else ("open", "passed_on")
            if asked and asked["state"] not in kept_open:
                return 409, {"code": "chat_question_closed", "message": "no"}
            kept |= {key: data.get(key) for key in ("to", "wake", "session", "card")}
            stored = self.stored(parts[1], self.add(parts[1], envelope))
            if asked:
                asked |= {"state": "answered", "answer_seq": stored["seq"]}
                asked |= {"closed_at": AT}
            if data.get("question"):
                by = (data.get("session"), data.get("card"))
                self.ask(parts[1], stored["seq"], yours=True, by=by)
            return 201, stored | {"heard": self.heard}
        if parts[2:] == ["messages"]:
            after, before = int(query.get("after", 0)), int(query.get("before", 10**9))
            numbers = [
                seq
                for seq in range(1, len(kept["messages"]) + 1)
                if after < seq < before
            ]
            limit = int(query["limit"])
            page = numbers[:limit] if "after" in query else numbers[-limit:]
            return 200, {
                "messages": [self.stored(parts[1], seq) for seq in page],
                "more": len(numbers) > limit,
            }
        if parts[2:] == ["read"]:
            self.reads.append((parts[1], data["seq"], data.get("session")))
            kept["unread"] = max(0, len(kept["messages"]) - data["seq"])
            return 204, {}
        return 200, self.row(parts[1], query.get("agent"))

    def ask(
        self,
        chat: str,
        seq: int,
        *,
        yours: bool,
        by: tuple[str | None, str | None] = (None, None),
        to: str | None = None,
    ) -> None:
        """Message ``seq`` is a question. Among Ada's own agents both sides are hers;
        ``by`` is the session and card that asked, ``to`` the card that is asked."""
        self.questions[chat, seq] = {
            "seq": seq,
            "state": "open",
            "passed_at": None,
            "closed_at": None,
            "answer_seq": None,
        }
        own = self.chats[chat]["contact"] is None
        self.sides[chat, seq] = (yours or own, not yours or own, by, to)

    def side(self, key: tuple[str, int], who: dict[str, Any]) -> tuple[bool, bool]:
        """Whether whoever asks the host asked it, and whether it is for them."""
        yours, theirs, (session, card), to = self.sides[key]
        mine = (who.get("session"), who.get("card"))
        if mine == (None, None):
            return yours, theirs
        wrote = mine[0] == session is not None or mine[1] == card is not None
        return yours and wrote, theirs and not wrote and to in (None, mine[1])

    def about(self, key: tuple[str, int], who: dict[str, Any]) -> dict[str, Any]:
        yours, for_you = self.side(key, who)
        return self.questions[key] | {"yours": yours, "for_you": for_you}

    def question(
        self, chat: str, more: list[str], who: dict[str, Any]
    ) -> tuple[int, dict[str, Any]]:
        if not more:
            here = [key for key in self.questions if key[0] == chat]
            return 200, {"questions": [self.about(key, who) for key in here]}
        key = (chat, int(more[0]))
        if key not in self.questions:
            return 404, {"code": "chat_question_not_found", "message": "no"}
        one, passed = self.questions[key], more[1] == "pass-on"
        if not self.side(key, who)[passed]:
            return 422, {"code": "validation_error", "message": "not yours"}
        state = "passed_on" if passed else "taken_back"
        if one["state"] != state:
            if one["state"] not in ("open", "passed_on"):
                return 409, {"code": "chat_question_closed", "message": "no"}
            one |= {"state": state, "passed_at" if passed else "closed_at": AT}
        return 200, self.about(key, who)

    def open_questions(self, who: dict[str, Any]) -> dict[str, Any]:
        found: dict[str, Any] = {"waiting": [], "asked": []}
        for key, one in self.questions.items():
            yours, for_you = self.side(key, who)
            if one["state"] in ("open", "passed_on") and (yours or for_you):
                found["waiting" if for_you else "asked"].append(
                    {
                        "chat_id": key[0],
                        "contact_id": self.chats[key[0]]["contact"],
                        "question": self.about(key, who),
                        "message": self.stored(*key),
                    }
                )
        return found

    def upgrade(self, handler: BaseHTTPRequestHandler) -> None:
        """Just enough of RFC 6455 for one listening session."""
        self.calls.append((handler.path, handler.headers["Authorization"], None, {}))
        # A WebSocket client takes no answer older than HTTP/1.1.
        handler.protocol_version = "HTTP/1.1"
        if self.handshake != 101:
            handler.send_error(self.handshake)
            return
        key = handler.headers["Sec-WebSocket-Key"] + MAGIC
        accept = base64.b64encode(hashlib.sha1(key.encode()).digest()).decode()
        handler.send_response(101)
        handler.send_header("Upgrade", "websocket")
        handler.send_header("Connection", "Upgrade")
        handler.send_header("Sec-WebSocket-Accept", accept)
        handler.end_headers()
        handler.wfile.flush()
        handler.close_connection = True
        handler.connection.settimeout(0.1)
        heard = b""
        while True:
            try:
                piece = handler.connection.recv(4096)
                if not piece:
                    return
                heard += piece
            except TimeoutError:
                pass
            except OSError:
                return
            while (frame := taken(heard)) is not None:
                opcode, body, heard = frame
                if opcode == 8:
                    self.said.put({"type": "closed"})
                    return
                if opcode == 1:
                    self.said.put(json.loads(body))
            try:
                told = self.tell.get_nowait()
            except queue.Empty:
                continue
            if isinstance(told, tuple):
                code, reason = told
                body = struct.pack("!H", code) + reason.encode()
                handler.wfile.write(bytes([0x88, len(body)]) + body)
                handler.wfile.flush()
                return
            body = json.dumps(told).encode()
            size = struct.pack("!BBH", 0x81, 126, len(body))
            handler.wfile.write(size + body)
            handler.wfile.flush()


def taken(data: bytes) -> tuple[int, bytes, bytes] | None:
    """One masked client frame off the front of `data`."""
    if len(data) < 6:
        return None
    assert data[1] & 0x80, "a client masks what it sends"
    size, at = data[1] & 0x7F, 2
    if size == 126:
        size, at = struct.unpack("!H", data[2:4])[0], 4
    elif size == 127:
        size, at = struct.unpack("!Q", data[2:10])[0], 10
    if len(data) < at + 4 + size:
        return None
    mask, body = data[at : at + 4], data[at + 4 : at + 4 + size]
    opened = bytes(byte ^ mask[number % 4] for number, byte in enumerate(body))
    return data[0] & 0x0F, opened, data[at + 4 + size :]


@contextmanager
def chat_host() -> Iterator[ChatHost]:
    host = ChatHost()
    with host_server(host):
        yield host


def login(
    binary: Binary,
    host: Host,
    allow: Callable[[str], object] | None = None,
    env: dict[str, str] = TRUST,
    project: tuple[str, ...] = ("--workspace", "none"),
) -> list[dict[str, Any]]:
    """Sign in. `allow` gets the link while the command still runs, as the
    person's browser does."""
    arguments = ("--host", host.url + "/host", *project, "--json")
    process = subprocess.Popen(
        [str(binary.executable), "login", *arguments],
        cwd=binary.directory,
        env={**binary.environment(), **env},
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
    )
    try:
        assert process.stdout is not None
        first = process.stdout.readline()
        if allow is not None and first:
            allow(json.loads(first)["verification_uri_complete"])
        rest, errors = process.communicate(timeout=40)
    finally:
        process.kill()
    assert process.returncode == 0, (first, rest, errors)
    return [json.loads(line) for line in (first + rest).splitlines()]


def login_unasked(binary: Binary, host: ChatHost) -> str:
    """Sign in before messages are set up, so that nothing waits; the link."""
    host.set_up = False
    link: str = login(binary, host)[0]["verification_uri_complete"]
    host.set_up = True
    return link


def signed_in(binary: Binary, host: ChatHost) -> str:
    """Sign in, and allow the machine as the person would in the browser."""
    link: str = login(binary, host, host.allow)[0]["verification_uri_complete"]
    public = link.split("#k=")[1].split(".")[0]
    assert chat(binary, "status").returncode == 0
    return public


def chat(binary: Binary, *args: str, stdin: str = "") -> Any:
    return run(binary, "chat", *args, env=TRUST, stdin=stdin)


def answered(binary: Binary, *args: str, stdin: str = "") -> Any:
    result = chat(binary, *args, "--json", stdin=stdin)
    assert result.returncode == 0, (result.stdout, result.stderr)
    return json.loads(result.stdout)
