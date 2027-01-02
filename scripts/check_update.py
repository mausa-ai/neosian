"""Update published releases to this build, and this build to a later one, while
neosian runs.

Run `dist build --artifacts=host` with the shell or PowerShell installer first. Each
start is a machine of its own: a release installed from GitHub with its installer,
registered with agents, a memory saved, and one agent's `neosian mcp` left open. Its
own updater then installs this build, which this script serves as GitHub would. With
--published the updater asks GitHub itself, for the version of the release checkout
(NEOSIAN_VERIFY_ROOT, or this tree).

Stand-ins: the agents' command lines, the note that says which release is newest, the
later build, which is this one under a higher version number, and the key that it is
signed with.
"""

import argparse
import contextlib
import functools
import hashlib
import io
import json
import os
import re
import subprocess
import sys
import tarfile
import tempfile
import threading
import time
import tomllib
import traceback
import urllib.error
import urllib.request
import zipfile
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from tests.contract.refresh_support import HOMES, Machine, machine  # noqa: E402
from tests.contract.release_support import SIGNED, Key, github  # noqa: E402
from tests.contract.support import Binary  # noqa: E402

WINDOWS = sys.platform == "win32"
EXE = ".exe" if WINDOWS else ""
INSTALLER = "neosian-installer.ps1" if WINDOWS else "neosian-installer.sh"
RELEASE = Path(os.getenv("NEOSIAN_VERIFY_ROOT", str(ROOT))).resolve()
VERSION = tomllib.loads((RELEASE / "Cargo.toml").read_text())["workspace"]["package"][
    "version"
]
GITHUB = "https://github.com"
RELEASES = "mausa-ai/neosian/releases"
# Before this release `neosian update` could not replace itself on Windows.
WINDOWS_UPDATES = (3, 7, 2)
# The last version that installs what GitHub gives out, without a signature.
UNSIGNED = (3, 14, 0)
# The last version whose update takes the place of the link that it was called by.
LOSES_THE_LINK = (3, 21, 0)
KEPT = "kept across the update"
# A shell stand-in serves the two agents that are asked to register neosian.
AGENTS = [c for c in HOMES if not WINDOWS or c not in ("claude-code", "codex")]


def number(version: str) -> tuple[int, ...]:
    return tuple(int(part) for part in version.split("."))


def starts() -> list[str]:
    """The release before this version and the first of its major."""
    found = re.findall(
        r"^## \[(\d+\.\d+\.\d+)\]",
        (RELEASE / "docs/CHANGELOG.md").read_text("utf-8"),
        re.M,
    )
    older = sorted({v for v in found if number(v) < number(VERSION)}, key=number)
    major = [v for v in older if number(v)[0] == number(VERSION)[0]]
    previous = next(v for v in reversed(older) if published(v))
    first = next((v for v in major if published(v)), previous)
    return list(dict.fromkeys((previous, first)))


@functools.cache
def published(version: str) -> bytes | None:
    url = f"{GITHUB}/{RELEASES}/download/v{version}/{INSTALLER}"
    for attempt in range(4):
        try:
            with urllib.request.urlopen(url, timeout=30) as answer:
                body: bytes = answer.read()
                return body
        except urllib.error.HTTPError as error:
            if error.code == 404:
                return None
        except OSError:
            pass
        time.sleep(2**attempt)
    raise RuntimeError(f"could not download {url}")


@dataclass
class Release:
    """What the updater is given: a version and its files."""

    version: str
    files: dict[str, bytes]


def archive() -> Path:
    found = [
        path
        for path in (ROOT / "target/distrib").glob("neosian-*")
        if path.name.endswith((".tar.xz", ".zip"))
    ]
    assert len(found) == 1, found
    return found[0]


def this_build(key: Key) -> Release:
    path = archive()
    files = {n: path.with_name(n).read_bytes() for n in (path.name, INSTALLER)}
    files[SIGNED] = key.release(VERSION, files)
    return Release(VERSION, files)


def later_build(work: Path, key: Key) -> Release:
    """This build under the next version number of the same length, signed."""
    major, minor, patch = number(VERSION)
    version = next(
        v
        for v in (f"{major}.{minor}.{patch + 1}", f"{major}.{minor + 1}.{patch}")
        if len(v) == len(VERSION)
    )
    old, new = VERSION.encode(), version.encode()

    def renumbered(data: bytes) -> bytes:
        path = work / f"later{EXE}"
        path.write_bytes(data.replace(old, new))
        path.chmod(0o755)
        if sys.platform == "darwin":
            subprocess.run(
                ["codesign", "--force", "--sign", "-", str(path)],
                check=True,
                capture_output=True,
            )
        return path.read_bytes()

    build = this_build(key)
    name = archive().name
    packed = io.BytesIO()
    if WINDOWS:
        with (
            zipfile.ZipFile(io.BytesIO(build.files[name])) as source,
            zipfile.ZipFile(packed, "w") as target,
        ):
            for entry in source.infolist():
                data = source.read(entry)
                own = Path(entry.filename).name == f"neosian{EXE}"
                target.writestr(entry, renumbered(data) if own else data)
    else:
        with (
            tarfile.open(fileobj=io.BytesIO(build.files[name])) as unpacked,
            tarfile.open(fileobj=packed, mode="w:xz", preset=0) as repacked,
        ):
            for member in unpacked.getmembers():
                stream = unpacked.extractfile(member) if member.isfile() else None
                data = stream.read() if stream else b""
                if member.isfile() and Path(member.name).name == "neosian":
                    data = renumbered(data)
                    member.size = len(data)
                repacked.addfile(member, io.BytesIO(data) if stream else None)
    files = {**build.files, name: packed.getvalue()}
    script = files[INSTALLER].replace(old, new)
    before, after = (hashlib.sha256(f[name]).hexdigest() for f in (build.files, files))
    files[INSTALLER] = script.replace(before.encode(), after.encode())
    files[SIGNED] = key.release(version, files)
    return Release(version, files)


@dataclass
class Session:
    """An agent's open connection to neosian, as the agent was told to start it."""

    process: subprocess.Popen[str]
    asked: int = 0

    def request(self, method: str, **params: Any) -> Any:
        assert self.process.stdin and self.process.stdout
        self.asked += 1
        message = {
            "jsonrpc": "2.0",
            "id": self.asked,
            "method": method,
            "params": params,
        }
        self.process.stdin.write(json.dumps(message) + "\n")
        self.process.stdin.flush()
        line = self.process.stdout.readline()
        assert line, f"neosian mcp ended with {self.process.wait(10)}"
        answer = json.loads(line)
        assert "result" in answer, answer
        return answer["result"]

    def memory(self, command: str, **arguments: str) -> str:
        result = self.request(
            "tools/call", name="memory", arguments={"command": command, **arguments}
        )
        text: str = result["content"][0]["text"]
        assert not result.get("isError"), text
        return text

    def close(self) -> None:
        assert self.process.stdin
        self.process.stdin.close()
        assert self.process.wait(20) == 0


@dataclass
class Installation:
    host: Machine
    extra: dict[str, str] = field(default_factory=dict)
    # Whether it installs only what is signed.
    signed: bool = False
    # Whether the update is asked for through the link that the installer puts on the PATH.
    linked: bool = False

    @property
    def program(self) -> Path:
        return self.host.binary.executable

    def called(self) -> Path:
        if WINDOWS or not self.linked:
            return self.program
        link = Path(self.environment()["HOME"]) / ".local/bin/neosian"
        if not link.is_symlink():
            link.parent.mkdir(parents=True, exist_ok=True)
            link.symlink_to(self.program)
        return link

    def environment(self) -> dict[str, str]:
        env = self.host.environment(**self.extra)
        system = [] if WINDOWS else ["/usr/bin", "/bin", "/usr/sbin", "/sbin"]
        rest = os.environ["PATH"].split(os.pathsep) if WINDOWS else system
        env["PATH"] = os.pathsep.join([env["PATH"], *rest])
        # Windows PowerShell cannot load its modules from PowerShell 7's.
        env.pop("PSMODULEPATH", None)
        return env

    def run(self, *command: str, stdin: str = "") -> str:
        result = subprocess.run(
            command,
            cwd=self.host.project,
            env=self.environment(),
            input=stdin,
            capture_output=True,
            text=True,
            encoding="utf-8",
            timeout=180,
            check=False,
        )
        assert result.returncode == 0, (command, result.stdout, result.stderr)
        return result.stdout

    def version(self) -> str:
        return self.run(str(self.program), "version").strip().removeprefix("neosian v")

    def server(self) -> list[str]:
        """How Cursor starts neosian, from its own settings."""
        path = self.host.home("cursor") / "mcp.json"
        servers = json.loads(path.read_text(encoding="utf-8"))["mcpServers"]
        entry = servers.get("neosian") or servers["neosian-memory"]
        return [entry["command"], *entry["args"]]

    def session(self) -> Session:
        process = subprocess.Popen(
            self.server(),
            cwd=self.host.project,
            env=self.environment(),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
            encoding="utf-8",
        )
        session = Session(process)
        client = {"name": "update-check", "version": "1"}
        session.request(
            "initialize",
            protocolVersion="2025-06-18",
            capabilities={},
            clientInfo=client,
        )
        return session

    def hooks(self) -> dict[str, list[str]]:
        """Every agent's commands that record, by agent and event."""
        found = {}
        for client, name in (
            ("claude-code", "settings.json"),
            ("codex", "hooks.json"),
            ("cursor", "hooks.json"),
        ):
            path = self.host.home(client) / name
            if client not in AGENTS or not path.exists():
                continue
            document = json.loads(path.read_text(encoding="utf-8"))
            for event, groups in document["hooks"].items():
                found[f"{client} {event}"] = [
                    hook["command"]
                    for group in groups
                    for hook in [group, *group.get("hooks", [])]
                    if " record" in hook.get("command", "")
                ]
        assert found, "no agent has a hook"
        return found


def install(version: str, work: Path) -> Installation:
    """A release as its own installer leaves it, registered with every agent."""
    work.mkdir()
    prefix = work / "install dir"
    host = machine(Binary(prefix / f"neosian{EXE}", work))
    place = Installation(
        host,
        {
            "NEOSIAN_INSTALL_DIR": str(prefix),
            "NEOSIAN_NO_MODIFY_PATH": "1",
            **({"LOCALAPPDATA": str(work / "local")} if WINDOWS else {}),
        },
    )
    script = work / INSTALLER
    body = published(version)
    assert body, f"{version} has no installer"
    script.write_bytes(body)
    shell = ["powershell", "-ExecutionPolicy", "Bypass", "-File"] if WINDOWS else ["sh"]
    place.run(*shell, str(script))
    assert place.version() == version
    clients = [f"--client={client}" for client in AGENTS]
    place.run(str(place.program), "setup", *clients, "--write", "--json")
    return place


def at_a_terminal(place: Installation) -> str:
    """`neosian status` under the `auto` policy, which updates first, as `neosian
    update` does; it takes the newest version from its last check, so that this
    script can name one that GitHub does not have yet."""
    command = [str(place.program), "status"]
    common: dict[str, Any] = {
        "cwd": place.host.project,
        "env": place.environment(),
        "stdin": subprocess.DEVNULL,
        "stderr": subprocess.PIPE,
        "timeout": 240,
        "check": False,
    }
    if sys.platform == "win32":
        import ctypes

        ctypes.windll.kernel32.AllocConsole()
        with open("CONOUT$", "w") as console:
            result = subprocess.run(command, stdout=console, **common)
    else:
        import pty

        primary, secondary = pty.openpty()

        def drain() -> None:
            with contextlib.suppress(OSError):
                while os.read(primary, 4096):
                    pass

        threading.Thread(target=drain, daemon=True).start()
        try:
            result = subprocess.run(command, stdout=secondary, **common)
        finally:
            os.close(secondary)
    notes: str = result.stderr.decode(errors="replace")
    assert result.returncode == 0, notes
    return notes


def update(place: Installation, version: str) -> None:
    said = f"neosian {version} is installed; restart running clients"
    if place.signed:
        called = place.called()
        notes = place.run(str(called), "update")
        assert said in notes, notes
        assert called == place.program or called.is_symlink()
        return
    home = place.host.binary.home
    config = home / "config.toml"
    text = config.read_text(encoding="utf-8") if config.exists() else ""
    assert "[update]" not in text
    config.write_text(f'{text}\n[update]\nmode = "auto"\n', encoding="utf-8")
    now = datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%SZ")
    (home / "binary-update-check").write_text(f"{now} {version}\n", encoding="utf-8")
    try:
        notes = at_a_terminal(place)
    finally:
        config.write_text(text, encoding="utf-8")
    assert said in notes, notes


def by_hand(place: Installation, version: str) -> None:
    """What the documentation says where `neosian update` cannot do it."""
    updater = place.program.with_name(f"neosian-update{EXE}")
    place.run(str(updater), "--tag", f"v{version}")
    place.run(str(place.program), "setup", "--refresh")


def works(place: Installation, version: str) -> None:
    """The installed release runs, and every agent starts that one."""
    assert place.version() == version
    program = str(place.program.resolve())
    for home in {place.host.home(client) for client in AGENTS}:
        for path in home.rglob("*"):
            if not path.is_file() or path.suffix not in (".json", ".toml", ".js"):
                continue
            text = path.read_text(encoding="utf-8")
            for wrong in ("(deleted)", ".previous-"):
                assert wrong not in text, (path, wrong)
    assert os.path.samefile(place.server()[0], program), place.server()
    for event, commands in place.hooks().items():
        assert len(commands) == 1, (event, commands)
        assert "neosian" in commands[0], (event, commands)
    again = json.loads(
        place.run(str(place.program), "setup", "--refresh", "--json"),
    )
    results = {row["client"]: row["result"] for row in again["clients"]}
    assert set(results.values()) == {"current"}, results
    # The hook an agent runs at a session's start gives it what was saved.
    [start] = place.hooks()["cursor sessionStart"]
    payload = {
        "hook_event_name": "sessionStart",
        "session_id": "after-the-update",
        "conversation_id": "after-the-update",
        "workspace_roots": [str(place.host.project)],
    }
    shell = ["powershell", "-Command"] if WINDOWS else ["sh", "-c"]
    if WINDOWS and start.startswith(('"', "'")):
        start = f"& {start}"
    context = place.run(*shell, start, stdin=json.dumps(payload))
    assert "/user/before" in context, context


def from_release(
    version: str, work: Path, release: Release, url: str | None, key: Key
) -> str:
    place = install(version, work)
    place.signed = number(version) > UNSIGNED
    place.linked = number(version) > LOSES_THE_LINK
    if url:
        place.extra["NEOSIAN_INSTALLER_GHE_BASE_URL"] = url
        if place.signed:
            key.trusted_by(place.program)
    session = place.session()
    session.memory("create", path="/user/before", content=KEPT)
    own = number(version)[0] == number(release.version)[0] and (
        not WINDOWS or number(version) >= WINDOWS_UPDATES
    )
    if own:
        update(place, release.version)
        # The old program still serves the session that was open.
        session.memory("create", path="/user/meanwhile", content=KEPT)
        assert KEPT in session.memory("view", path="/user/before")
        session.close()
    else:
        session.close()
        by_hand(place, release.version)
    works(place, release.version)
    session = place.session()
    for name in ("before", "meanwhile")[: 2 if own else 1]:
        assert KEPT in session.memory("view", path=f"/user/{name}")
    session.close()
    how = "with a session open" if own else "by hand, with nothing running"
    return f"updated {how}"


def setup_waits(place: Installation, meanwhile: Callable[[], None]) -> None:
    """`neosian setup --write` waits for an answer while `meanwhile` happens."""
    if sys.platform == "win32":
        meanwhile()
        return
    import pty
    import select

    primary, secondary = pty.openpty()
    process = subprocess.Popen(
        [str(place.program), "setup", "--write"],
        cwd=place.host.project,
        env=place.environment(),
        stdin=secondary,
        stdout=secondary,
        stderr=secondary,
    )
    os.close(secondary)
    text, answered, deadline = b"", 0, time.monotonic() + 300
    while time.monotonic() < deadline:
        ready, _, _ = select.select([primary], [], [], 0.2)
        if ready:
            try:
                chunk = os.read(primary, 4096)
            except OSError:
                break
            if not chunk:
                break
            text += chunk
        elif process.poll() is not None:
            break
        # The list to move in ends with "q cancels.", the numbers with "q cancels: ".
        asked = text.count(b"q cancels")
        if asked > answered:
            if not answered:
                meanwhile()
            os.write(primary, b"\n")
            answered = asked
    os.close(primary)
    said = text.decode(errors="replace")
    assert process.wait(30) == 0 and answered, said


def to_later(start: str, work: Path, build: Release, later: Release, key: Key) -> str:
    """This build is the one that runs, updates itself and is replaced. It takes only
    what is signed, so it is given the key of this check in the place of its own."""
    place = install(start, work)
    place.signed = number(start) > UNSIGNED
    with github(build.version, build.files) as url:
        place.extra["NEOSIAN_INSTALLER_GHE_BASE_URL"] = url
        if place.signed:
            key.trusted_by(place.program)
            update(place, build.version)
        else:
            by_hand(place, build.version)
    place.signed = place.linked = True
    key.trusted_by(place.program)
    assert place.version() == build.version
    session = place.session()
    session.memory("create", path="/user/before", content=KEPT)
    with github(later.version, later.files) as url:
        place.extra["NEOSIAN_INSTALLER_GHE_BASE_URL"] = url
        setup_waits(place, lambda: update(place, later.version))
    session.memory("create", path="/user/meanwhile", content=KEPT)
    works(place, later.version)
    session.close()
    also = "" if WINDOWS else " and a setup waiting"
    return f"updated with a session open{also}"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--published", action="store_true")
    args = parser.parse_args()
    failed = []
    with tempfile.TemporaryDirectory(
        prefix="neosian-update-", ignore_cleanup_errors=True
    ) as directory:
        work = Path(directory).resolve()
        key = Key.make(work)
        build = Release(VERSION, {}) if args.published else this_build(key)
        served = (
            contextlib.nullcontext(None)
            if args.published
            else github(build.version, build.files)
        )
        with served as url, ThreadPoolExecutor() as pool:
            before = starts()
            jobs = {
                f"{version} to {VERSION}": pool.submit(
                    from_release, version, work / f"from {version}", build, url, key
                )
                for version in before
            }
            if not args.published:
                later = later_build(work, key)
                jobs[f"{VERSION} to a later one"] = pool.submit(
                    to_later, before[0], work / "to later", build, later, key
                )
            for name, job in jobs.items():
                try:
                    print(f"{name}: {job.result()}", flush=True)
                except Exception as error:
                    traceback.print_exc()
                    lines = [line.strip() for line in str(error).splitlines()]
                    failed.append(f"FAILED {name}: {' / '.join(filter(None, lines))}")
    print("\n".join(failed))
    if failed:
        sys.exit(1)


if __name__ == "__main__":
    main()
