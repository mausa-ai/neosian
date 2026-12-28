"""One profile over several projects on a server that is far away: a few are asked
at the same time, one that refuses is named, and a busy server is asked again."""

from __future__ import annotations

import json
import subprocess
import threading
import time
import urllib.error
import urllib.request
from collections import Counter
from collections.abc import Iterator
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Any

import pytest

from tests.contract.profile_support import PROFILE, bind, install, rpc
from tests.contract.support import Binary, serve

NAMES = [f"project-{number}" for number in range(6)]
SCOPES = {name: f"workspace:{name}" for name in NAMES}


class Far:
    """The way to the server: slow, and refusing where the test says so."""

    def __init__(self, server: Any) -> None:
        self.server = server
        self.refuses: set[str] = set()
        self.busy: Counter[str] = Counter()
        self.wait = "1"
        self.asked: list[str] = []
        self.seconds = 0.15
        self.open = self.most = 0
        self.lock = threading.Lock()

    def answer(self, request: Any, path: str, raw: bytes | None) -> None:
        scope = json.loads(raw)["scope"] if raw and b'"scope"' in raw else ""
        with self.lock:
            self.asked.append(path)
            self.open += 1
            self.most = max(self.most, self.open)
            busy = self.busy[path] > 0
            self.busy[path] -= busy
        time.sleep(self.seconds)
        headers = {"Content-Type": "application/json"}
        if busy:
            headers["Retry-After"] = self.wait
            error = {"code": "rate_limited", "message": "busy", "details": {}}
            status, body = 429, json.dumps({"error": error}).encode()
        elif scope in self.refuses:
            error = {"code": "forbidden", "message": "no access", "details": {}}
            status, body = 403, json.dumps({"error": error}).encode()
        else:
            url = f"{self.server.url}{path}"
            token = request.headers["Authorization"]
            onward = urllib.request.Request(
                url, raw, {"Authorization": token, **headers}
            )
            try:
                with urllib.request.urlopen(onward, timeout=20) as reply:
                    status, body = reply.status, reply.read()
            except urllib.error.HTTPError as error:
                status, body = error.code, error.read()
        with self.lock:
            self.open -= 1
        request.send_response(status)
        for name, value in {**headers, "Content-Length": str(len(body))}.items():
            request.send_header(name, value)
        request.end_headers()
        request.wfile.write(body)


@contextmanager
def far(server: Any) -> Iterator[tuple[Far, str]]:
    way = Far(server)

    class Handler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def do_GET(self) -> None:
            way.answer(self, self.path, None)

        def do_POST(self) -> None:
            length = int(self.headers["Content-Length"])
            way.answer(self, self.path, self.rfile.read(length))

        def log_message(self, format: str, *args: Any) -> None:
            pass

    proxy = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    proxy.daemon_threads = True
    threading.Thread(target=proxy.serve_forever, daemon=True).start()
    try:
        yield way, f"http://127.0.0.1:{proxy.server_port}"
    finally:
        proxy.shutdown()
        proxy.server_close()


@pytest.fixture
def way(binary: Binary, monkeypatch: pytest.MonkeyPatch) -> Iterator[Far]:
    """Six projects, a document and a message to the user in each."""
    scope = '[[clients.scopes]]\nscope = "{}"\nread = true\nwrite = true\n'
    grants = binary.directory / "grants.toml"
    grants.write_text(
        'grant_format = 1\n[[clients]]\nactor = "client:contract"\noperator = true\n'
        + "".join(scope.format(value) for value in SCOPES.values())
    )
    head, _ = PROFILE.split("[[mounts]]")
    mount = (
        '[[mounts]]\nsource = "knowledge"\nscope = "{}"\npath = "{}"\naccess = "rw"\n'
    )
    install(
        binary,
        head.replace('"/project/skills/review"', "")
        + "".join(mount.format(scope, name) for name, scope in SCOPES.items()),
    )
    monkeypatch.setenv("WORKSPACE_TOKEN", "contract-admin")
    env = {
        "NEOSIAN_SERVE_GRANTS": str(grants),
        "NEOSIAN_SERVE_TOKEN": "client:contract=contract-admin",
    }
    with serve(binary, extra_env=env) as server, far(server) as (found, url):
        bind(binary, "--url", url, "--token-env", "WORKSPACE_TOKEN")
        found.seconds = 0
        for name, scope in SCOPES.items():
            text = f"A pelican in {name}.\n"
            server.post("memory/write", scope=scope, path="notes/one", content=text)
            said = ask(
                binary, "messages", "send", "--target", f"/{name}", "--body", name
            )
            assert said.returncode == 0, said.stderr
        found.seconds = 0.15
        found.asked.clear()
        found.most = 0
        yield found


def ask(binary: Binary, *args: str) -> subprocess.CompletedProcess[str]:
    return binary.run(*args, "--profile", "portable")


READS = (
    ("memory", "view", "/"),
    ("memory", "search", "pelican"),
    ("messages", "list"),
)


@pytest.mark.parametrize("command", READS)
def test_a_few_are_asked_at_the_same_time(
    binary: Binary, way: Far, command: tuple[str, ...]
) -> None:
    # A person's list of messages has the newest first; the answer itself does not.
    plain = ("--json",) if command[0] == "messages" else ()
    answer = ask(binary, *command, *plain)
    assert answer.returncode == 0, answer.stderr
    # neosian cloud takes four from an account; one stays for its other sessions.
    assert way.most == 3
    places = [answer.stdout.index(name) for name in NAMES]
    assert places == sorted(places), "the projects keep their order"


@pytest.mark.parametrize("command", READS)
def test_a_project_that_refuses_is_named_beside_the_others(
    binary: Binary, way: Far, command: tuple[str, ...]
) -> None:
    way.refuses = {SCOPES["project-3"]}
    answer = ask(binary, *command)
    assert answer.returncode == 0, answer.stderr
    assert "/project-3 was not read: no access" in answer.stdout
    assert all(name in answer.stdout for name in NAMES)
    way.refuses = set(SCOPES.values())
    answer = ask(binary, *command)
    assert answer.returncode != 0
    assert "no access" in answer.stdout + answer.stderr


def test_an_agent_is_told_which_project_is_missing(binary: Binary, way: Far) -> None:
    way.refuses = {SCOPES["project-3"]}
    calls: list[tuple[str, dict[str, Any]]] = [
        ("memory", {"command": "view", "path": "/"}),
        ("search_memory", {"query": "pelican"}),
        ("messages", {"command": "list"}),
    ]
    for answer in rpc(binary, calls)[2:]:
        [content] = answer["result"]["content"]
        assert "/project-3 was not read: no access" in content["text"], content
        assert "project-4" in content["text"]


def test_a_busy_server_is_asked_again_after_the_time_it_names(
    binary: Binary, way: Far
) -> None:
    listing = "/v1/memory/list_documents"
    way.busy[listing] = 2
    begun = time.monotonic()
    answer = ask(binary, "memory", "view", "/")
    assert answer.returncode == 0, answer.stderr
    assert "was not read" not in answer.stdout
    assert time.monotonic() - begun > 1
    assert way.asked.count(listing) == len(NAMES) + 2
    # A wait that long is for a person to decide.
    way.busy[listing], way.wait = 1, "60"
    way.asked.clear()
    answer = ask(binary, "memory", "view", "/project-0")
    assert answer.returncode != 0 and "busy" in answer.stdout + answer.stderr
    assert way.asked.count(listing) == 1
