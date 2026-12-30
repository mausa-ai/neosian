"""The chat formats over pyca/cryptography, with no product code: what a
person's browser and another person's machine do. `vectors.json`, which the
Rust unit tests read, came from the same formats in the host's own tests."""

from __future__ import annotations

import base64
import hashlib
import json
import os
import uuid
from dataclasses import dataclass, field
from typing import Any

from cryptography.hazmat.primitives.asymmetric.ed25519 import (
    Ed25519PrivateKey,
    Ed25519PublicKey,
)
from cryptography.hazmat.primitives.asymmetric.x25519 import (
    X25519PrivateKey,
    X25519PublicKey,
)
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives.hashes import SHA256
from cryptography.hazmat.primitives.hpke import AEAD, KDF, KEM, Suite
from cryptography.hazmat.primitives.kdf.hkdf import HKDF

LABEL = "neosian chat 1 "
SUITE = Suite(KEM.X25519, KDF.HKDF_SHA256, AEAD.AES_256_GCM)
Part = str | bytes | int


def b64(data: bytes) -> str:
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode()


def unb64(text: str) -> bytes:
    return base64.urlsafe_b64decode(text + "=" * (-len(text) % 4))


def joined(*parts: Part) -> bytes:
    out = b""
    for part in parts:
        data = part if isinstance(part, bytes) else str(part).encode()
        out += len(data).to_bytes(4, "big") + data
    return out


def labelled(label: str, *parts: Part) -> bytes:
    return joined(LABEL + label, *parts)


def derive(secret: bytes, label: str) -> bytes:
    return HKDF(SHA256(), 32, None, (LABEL + label).encode()).derive(secret)


def compact(value: dict[str, Any]) -> bytes:
    return json.dumps(value, separators=(",", ":"), ensure_ascii=False).encode()


def seal(public: str, info: bytes, data: bytes) -> str:
    key = X25519PublicKey.from_public_bytes(unb64(public))
    return b64(SUITE.encrypt(data, key, info))


@dataclass
class Person:
    """An account's keys. The seeds never reach the fake host's answers."""

    name: str
    account: str = field(default_factory=lambda: str(uuid.uuid4()))
    seeds: list[bytes] = field(default_factory=lambda: [os.urandom(32)])

    @property
    def generation(self) -> int:
        return len(self.seeds)

    def signer(self, generation: int) -> Ed25519PrivateKey:
        seed = derive(self.seeds[generation - 1], "sign")
        return Ed25519PrivateKey.from_private_bytes(seed)

    def reader(self, generation: int) -> X25519PrivateKey:
        seed = derive(self.seeds[generation - 1], "encrypt")
        return X25519PrivateKey.from_private_bytes(seed)

    def bundle(self, generation: int | None = None) -> dict[str, Any]:
        number = generation or self.generation
        encrypt = b64(self.reader(number).public_key().public_bytes_raw())
        sign = b64(self.signer(number).public_key().public_bytes_raw())
        previous = None
        if number > 1:
            follows = labelled("bundle", self.account, number, encrypt, sign)
            previous = b64(self.signer(number - 1).sign(follows))
        return {
            "account": self.account,
            "generation": number,
            "encrypt": encrypt,
            "sign": sign,
            "previous": previous,
        }

    def bundles(self) -> list[dict[str, Any]]:
        return [self.bundle(number + 1) for number in range(self.generation)]

    def keyring(
        self, public: str, proof: str, remote: dict[str, Any] | None = None
    ) -> str:
        """What this person's browser seals to a machine it allows."""
        plain = {
            "v": 1,
            "account": self.account,
            "first": 1,
            "seeds": [b64(seed) for seed in self.seeds],
            "proof": proof,
        }
        if remote is not None:
            plain["remote"] = remote
        info = labelled("keyring", self.account, public)
        return seal(public, info, compact(plain))

    def card(self, other: Person, generation: int = 1) -> str:
        """The contact card this person's browser keeps about `other`."""
        plain = {
            "v": 1,
            "account": other.account,
            "name": other.name,
            "bundles": [other.bundle(generation)],
        }
        return self.seal_own("card", other.account, plain)

    def seal_own(self, label: str, name: str, plain: dict[str, Any]) -> str:
        nonce = os.urandom(12)
        key = AESGCM(derive(self.seeds[-1], "self"))
        aad = labelled(label, self.account, name)
        return b64(nonce + key.encrypt(nonce, compact(plain), aad))

    def open_own(self, label: str, name: str, blob: str) -> dict[str, Any]:
        sealed = unb64(blob)
        key = AESGCM(derive(self.seeds[-1], "self"))
        aad = labelled(label, self.account, name)
        found: dict[str, Any] = json.loads(key.decrypt(sealed[:12], sealed[12:], aad))
        return found

    def write(
        self,
        members: list[Person],
        chat: str,
        text: str,
        kind: str = "message",
        agent: str | None = None,
        sent_at: str = "2026-12-25T18:04:05.123Z",
        **about: Any,
    ) -> dict[str, Any]:
        content = os.urandom(32)
        envelope: dict[str, Any] = {
            "v": 1,
            "chat": chat,
            "id": str(uuid.uuid4()),
            "kind": kind,
            "from": self.account,
            "generation": self.generation,
            "sent_at": sent_at,
        }
        head = header(envelope)
        envelope["keys"] = []
        for member in members:
            bundle = member.bundle()
            info = labelled("key", member.account, bundle["generation"], head)
            envelope["keys"].append(
                {
                    "account": member.account,
                    "generation": bundle["generation"],
                    "key": seal(bundle["encrypt"], info, content),
                }
            )
        plain = {"v": 1, "text": text, "reply_to": None, "agent": agent, **about}
        body = AESGCM(content).encrypt(bytes(12), compact(plain), head)
        envelope["body"] = b64(body)
        signature = self.signer(self.generation).sign(signed(envelope))
        envelope["signature"] = b64(signature)
        return envelope

    def read(self, sender: Person, envelope: dict[str, Any]) -> dict[str, Any]:
        """Check an envelope's signature and open it as one of its members."""
        sign = unb64(sender.bundle(envelope["generation"])["sign"])
        Ed25519PublicKey.from_public_bytes(sign).verify(
            unb64(envelope["signature"]), signed(envelope)
        )
        head = header(envelope)
        mine = next(key for key in envelope["keys"] if key["account"] == self.account)
        number = mine["generation"]
        info = labelled("key", self.account, number, head)
        content = SUITE.decrypt(unb64(mine["key"]), self.reader(number), info)
        plain = AESGCM(content).decrypt(bytes(12), unb64(envelope["body"]), head)
        opened: dict[str, Any] = json.loads(plain)
        return opened


def header(envelope: dict[str, Any]) -> bytes:
    names = ("chat", "id", "kind", "from", "generation", "sent_at")
    return labelled("header", *(envelope[name] for name in names))


def signed(envelope: dict[str, Any]) -> bytes:
    keys: list[Part] = []
    for key in envelope["keys"]:
        keys += [key["account"], key["generation"], key["key"]]
    return labelled(
        "message",
        header(envelope),
        hashlib.sha256(joined(*keys)).digest(),
        hashlib.sha256(unb64(envelope["body"])).digest(),
    )
