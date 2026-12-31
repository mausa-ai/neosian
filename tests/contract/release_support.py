"""A stand-in for GitHub that gives out a signed release, and a build that trusts
the key it is signed with. The build's own keys stand in the program as text; here
they are replaced by one that the test makes, in the file and nowhere else, so no
setting can ever make a released neosian trust another key."""

from __future__ import annotations

import base64
import contextlib
import hashlib
import http.server
import json
import re
import subprocess
import sys
import threading
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path
from typing import Any

RELEASES = "mausa-ai/neosian/releases"
LABEL = b"neosian release 1\n"
SIGNED = "neosian-signed.json"
OLD = "2026-01-01T00:00:00Z"
PINNED = Path(__file__).resolve().parents[2] / "crates/neosian/src/update/signed.rs"


def openssl(*command: str, given: bytes | None = None) -> bytes:
    return subprocess.run(
        ("openssl", *command), input=given, capture_output=True, check=True
    ).stdout


@dataclass
class Key:
    path: Path

    @classmethod
    def make(cls, folder: Path) -> Key:
        path = folder / "release.pem"
        curve = ("-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256")
        path.write_bytes(openssl("genpkey", *curve))
        return cls(path)

    @property
    def public(self) -> bytes:
        shown = openssl("pkey", "-in", str(self.path), "-pubout", "-outform", "DER")
        return base64.b64encode(shown[-65:])

    def release(self, version: str, files: dict[str, bytes], at: str = OLD) -> bytes:
        """The signed list of these files, as `scripts/release/sign.py` makes it."""
        said = json.dumps(
            {
                "version": version,
                "commit": "0" * 40,
                "at": at,
                "files": {n: hashlib.sha256(b).hexdigest() for n, b in files.items()},
                "new": ["Login asks nothing any more."],
            }
        )
        made = openssl(
            "dgst", "-sha256", "-sign", str(self.path), given=LABEL + said.encode()
        )
        signature = base64.b64encode(made).decode()
        return json.dumps({"release": said, "signature": signature}).encode()

    def trusted_by(self, program: Path) -> None:
        """This key in the place of the second one that `program` knows."""
        keys = re.findall(r'^    "([A-Za-z0-9+/=]{88})",$', PINNED.read_text(), re.M)
        assert len(keys) == 2, keys
        data = program.read_bytes()
        assert data.count(keys[1].encode()) == 1
        program.write_bytes(data.replace(keys[1].encode(), self.public))
        if sys.platform == "darwin":
            sign = ("codesign", "--force", "--sign", "-", str(program))
            subprocess.run(sign, check=True, capture_output=True)


@contextlib.contextmanager
def github(version: str, files: dict[str, bytes]) -> Iterator[str]:
    """What an updater and an installer ask a GitHub for, on this machine."""

    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self) -> None:
            api = f"/api/v3/repos/{RELEASES}"
            download = f"/{RELEASES}/download/v{version}/"
            body = None
            if self.path in (f"{api}/latest", f"{api}/tags/v{version}"):
                assets = [
                    {"name": n, "url": u, "browser_download_url": u}
                    for n in files
                    for u in [f"{url}{download}{n}"]
                ]
                name = f"v{version}"
                body = json.dumps(
                    {
                        "tag_name": name,
                        "name": name,
                        "url": url + self.path,
                        "draft": False,
                        "prerelease": False,
                        "assets": assets,
                    }
                ).encode()
            elif self.path.startswith(download):
                body = files.get(self.path.removeprefix(download))
            self.send_response(200 if body else 404)
            self.send_header("Content-Length", str(len(body or b"")))
            self.end_headers()
            self.wfile.write(body or b"")

        def log_message(self, *_: Any) -> None:
            pass

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    url = f"http://127.0.0.1:{server.server_port}"
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        yield url
    finally:
        server.shutdown()
        server.server_close()
