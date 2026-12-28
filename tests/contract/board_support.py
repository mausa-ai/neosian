"""The stand-in host with boards beside its chats, as the real one keeps them."""

from __future__ import annotations

import uuid
from collections.abc import Iterator
from contextlib import contextmanager
from typing import Any
from urllib.parse import parse_qs

from tests.contract.chat_support import AT, ChatHost
from tests.contract.test_machine_login import host_server


class BoardHost(ChatHost):
    """A board is a chat of its own kind: entries, nothing unread, and a note."""

    # A host from before boards, which knows no kind of chat.
    old = False
    # How many boards stand on one page of their list.
    listed = 100
    # The number that the entries of a board begin after.
    ahead = 0
    # Somebody writes on a board while it goes on elsewhere.
    raced = False
    # Takes what is written and then answers nothing.
    silent = False

    def board(self, title: str, *, own: bool = False) -> str:
        """A board that Bo made for a chat with Ada."""
        chat = self.open(f"Chat about {title}", own=own)
        place = self.open(title, own=own)
        self.chats[place] |= {"kind": "board", "of": chat}
        return place

    def entry(self, place: str, writer: dict[str, Any], /, **said: Any) -> str:
        """Bo's agent, with the card ``writer``, writes on a shared board."""
        envelope = self.bo.write(
            [self.bo, self.ada], place, said["do"], "entry", card=writer, entry=said
        )
        self.add(place, envelope)
        name: str = envelope["id"]
        return name

    def entries(self, place: str) -> list[dict[str, Any]]:
        """What Ada's side wrote on a board, as another reader opens it."""
        reader = self.bo if self.chats[place]["contact"] else self.ada
        return [
            reader.read(self.ada, envelope)
            for envelope in self.chats[place]["messages"]
            if envelope["kind"] == "entry" and envelope["from"] == self.ada.account
        ]

    def boards(self) -> list[str]:
        return [chat for chat, kept in self.chats.items() if kept.get("kind")]

    def row(self, chat: str, agent: str | None = None) -> dict[str, Any]:
        kept = self.chats[chat]
        found = super().row(chat, agent)
        if self.old:
            return found
        about = {"note": kept.get("note"), "note_version": kept.get("note_version", 0)}
        places = {"chat_id": kept.get("of"), "board_id": self.board_of(chat)}
        return found | {"kind": kept.get("kind", "chat"), **about, **places}

    def board_of(self, chat: str) -> str | None:
        found = (one for one, kept in self.chats.items() if kept.get("of") == chat)
        return next(found, None)

    def fits(self, board: dict[str, Any], chat: str | None) -> str | None:
        """Why a board cannot belong to a chat."""
        if chat is None:
            return "validation_error" if board["contact"] else None
        if self.chats[chat]["contact"] != board["contact"]:
            return "chat_board_elsewhere"
        return "chat_has_board" if self.board_of(chat) else None

    def chat(self, path: Any, data: dict[str, Any]) -> tuple[int, dict[str, Any]]:
        query = {key: values[0] for key, values in parse_qs(path.query).items()}
        parts = path.path.split("/")[2:]
        if self.old and ("kind" in data or parts[2:] == ["note"]):
            return 422, {"code": "validation_error", "message": "no"}
        if parts == ["chats"] and data.get("kind") == "board":
            assert not data.keys() & {"message", "to", "wake", "question"}
            assert data["id"] not in self.chats
            made = {
                "contact": data["contact_id"],
                "messages": [data["title"], *data.get("entries", [])],
                "unread": 0,
                "kind": "board",
                "note": data["note"],
                "note_version": 1,
                "of": data["chat_id"],
            }
            if why := self.fits(made, data["chat_id"]):
                return 409, {"code": why, "message": "no"}
            if old := data.get("in_place_of"):
                kept = self.chats[old["board_id"]]
                if kept["note_version"] != old["replaces"]:
                    return 409, {"code": "chat_note_changed", "message": "no"}
                if self.raced or old["last_seq"] != len(kept["messages"]):
                    return 409, {"code": "chat_board_changed", "message": "no"}
                kept |= {"note": old["note"], "note_version": old["replaces"] + 1}
                kept["of"] = None
            self.chats[data["id"]] = made
            return 201, self.row(data["id"])
        if parts == ["chats"] and not data and not self.old:
            wanted = query.get("kind", "chat")
            found, answer = super().chat(path, data)
            rows = [one for one in answer["chats"] if one["kind"] == wanted]
            if wanted == "chat":
                return found, answer | {"chats": rows}
            # Its times are places in the list, so that a page has a next one.
            first = int(query["before"][17:19]) if "before" in query else 0
            last = first + self.listed
            after = f"2026-12-28T10:00:{last:02d}+00:00" if rows[last:] else None
            return found, {"chats": rows[first:last], "next": after}
        kept = self.chats.get(parts[1], {}) if len(parts) > 1 else {}
        if parts[2:] == ["board"]:
            board = self.chats[data["board_id"]]
            if why := self.fits(board, parts[1]):
                return 409, {"code": why, "message": "no"}
            board["of"] = parts[1]
            return 200, self.row(data["board_id"])
        if parts[2:] == ["note"]:
            if (kept.get("note_version") or 0) != data["replaces"]:
                return 409, {"code": "chat_note_changed", "message": "no"}
            kept |= {"note": data["note"], "note_version": data["replaces"] + 1}
            return 200, {"note": data["note"], "version": kept["note_version"]}
        if parts[2:] == ["messages"] and data:
            kinds = ("entry", "title") if kept.get("kind") else ("message", "title")
            assert data["envelope"]["kind"] in kinds
            calls = ("to", "wake", "question", "answers")
            assert not kept.get("kind") or not any(data.get(key) for key in calls)
            written = super().chat(path, data)
            self.unheard = self.silent
            return written
        if parts[2:] == ["messages"] and self.unheard:
            return 503, {"code": "unavailable", "message": "no"}
        return super().chat(path, data)

    unheard = False

    def stored(self, chat: str, seq: int) -> dict[str, Any]:
        found = super().stored(chat, seq)
        ahead = self.ahead if self.chats[chat].get("kind") else 0
        return found | {"seq": seq + ahead}


@contextmanager
def board_host() -> Iterator[BoardHost]:
    host = BoardHost()
    with host_server(host):
        yield host


def card(name: str) -> dict[str, Any]:
    return {"id": str(uuid.uuid4()), "name": name, "colour": "#1499da"}


__all__ = ["AT", "BoardHost", "board_host", "card"]
