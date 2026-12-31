"""`neosian update` takes a release that carries neosian's signature and hands over
to its refresh (DESIGN §40.48); a new major waits for its person. Where the person
said so, neosian does the same by itself once the agents are quiet."""

from __future__ import annotations

import contextlib
import io
import json
import os
import shutil
import subprocess
import tarfile
import threading
import time
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

from tests.contract.refresh_support import (
    CLIENTS,
    FORMER,
    RECEIPT,
    SERVER,
    Machine,
    by_client,
    machine,
    migrations,
    outdated_adapter,
    renamed,
)
from tests.contract.release_support import SIGNED, Key, github
from tests.contract.support import Binary, package_version

pytestmark = pytest.mark.skipif(os.name == "nt", reason="POSIX terminal")


def terminal(argv: list[str], env: dict[str, str], cwd: Path) -> tuple[int, str, str]:
    """Run with stdout on a pseudo-terminal, so status is the human door."""
    import pty

    primary, secondary = pty.openpty()
    chunks: list[bytes] = []

    def drain() -> None:
        while True:
            try:
                chunk = os.read(primary, 4096)
            except OSError:
                return
            if not chunk:
                return
            chunks.append(chunk)

    reader = threading.Thread(target=drain)
    reader.start()
    try:
        result = subprocess.run(
            argv,
            stdin=subprocess.DEVNULL,
            stdout=secondary,
            stderr=subprocess.PIPE,
            env=env,
            cwd=cwd,
            timeout=60,
            check=False,
        )
    finally:
        os.close(secondary)
    reader.join(timeout=10)
    os.close(primary)
    text = b"".join(chunks).decode().replace("\r\n", "\n")
    return result.returncode, text, result.stderr.decode()


ARCHIVES = [
    f"neosian-{arch}-{system}.tar.xz"
    for system in ("apple-darwin", "unknown-linux-gnu")
    for arch in ("aarch64", "x86_64")
]


def packed(name: str, program: str) -> bytes:
    made = io.BytesIO()
    with tarfile.open(fileobj=made, mode="w:xz", preset=0) as archive:
        member = tarfile.TarInfo(f"{name.removesuffix('.tar.xz')}/neosian")
        member.size, member.mode = len(program.encode()), 0o755
        archive.addfile(member, io.BytesIO(program.encode()))
    return made.getvalue()


def next_patch() -> str:
    base, patch = package_version().rsplit(".", 1)
    return f"{base}.{int(patch) + 1}"


@contextlib.contextmanager
def installation(
    host: Machine, newer: str, reject: bool = False
) -> Iterator[tuple[Path, dict[str, str], dict[str, bytes]]]:
    """This build as the running release, and a GitHub with a signed newer one: it
    reports `newer` to `version` and runs this build for everything else (or, with
    `reject`, refuses the refresh as a release without it would)."""
    binary = host.binary
    prefix = host.root / "install dir"
    prefix.mkdir()
    running = prefix / "neosian"
    shutil.copy2(binary.executable, running)
    key = Key.make(host.root)
    key.trusted_by(running)
    log = host.root / "installed-release.log"
    program = (
        "#!/bin/sh\n"
        f"[ \"$1\" = version ] && echo 'neosian v{newer}' && exit\n"
        f"echo \"$*\" >> '{log}'\n"
        + (
            "[ \"$1\" = setup ] && echo 'unexpected argument' >&2 && exit 2\n"
            if reject
            else ""
        )
        + f"exec '{binary.executable}' \"$@\"\n"
    )
    files = {name: packed(name, program) for name in ARCHIVES}
    files[SIGNED] = key.release(newer, files)
    receipts = host.root / "receipt"
    receipts.mkdir()
    (receipts / "neosian-receipt.json").write_text(
        json.dumps(
            {
                "install_prefix": str(prefix),
                "binaries": ["neosian"],
                "version": package_version(),
                "provider": {"source": "cargo-dist", "version": "0.32.0"},
                "source": {
                    "release_type": "github",
                    "owner": "mausa-ai",
                    "name": "neosian",
                    "app_name": "neosian",
                },
            }
        )
    )
    # The stand-in scripts need the system tools; no client CLI is involved.
    path = f"{host.root / 'commands'}{os.pathsep}/usr/bin{os.pathsep}/bin"
    with github(newer, files) as url:
        extra = {
            "AXOUPDATER_CONFIG_PATH": str(receipts),
            "NEOSIAN_INSTALLER_GHE_BASE_URL": url,
            "PATH": path,
        }
        yield running, extra, files


def run_in(
    host: Machine, env: dict[str, str], *command: str
) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        command,
        cwd=host.project,
        env=env,
        capture_output=True,
        text=True,
        timeout=60,
        check=False,
    )


def test_an_update_refreshes_what_is_registered(binary: Binary) -> None:
    host = machine(binary)
    result = host.run("setup", "--client=opencode", "--client=pi", "--write")
    assert result.returncode == 0, result.stdout + result.stderr
    plugin = host.home("opencode") / "plugins/neosian-record.js"
    outdated_adapter(plugin)
    newer = next_patch()
    with installation(host, newer) as (running, extra, _):
        env = host.environment(**extra)
        code, said, notes = terminal([str(running), "update"], env, host.project)
    assert code == 0, said + notes
    log = (host.root / "installed-release.log").read_text()
    assert log == "setup --refresh\n"
    assert notes.startswith("Refreshing"), notes
    receipt = json.loads((host.root / "receipt/neosian-receipt.json").read_text())
    assert receipt["version"] == newer
    assert sorted(os.listdir(running.parent)) == ["neosian"]
    assert "OpenCode: updated" in said and "Pi: current" in said
    assert said.rstrip().endswith(
        "Restart OpenCode to load these changes.\n"
        f"neosian {newer} is installed; restart running clients so they use it."
    )
    assert not (binary.home / "update").exists()
    assert "__NEOSIAN_RECORD_ARGV__" not in plugin.read_text()
    assert "an earlier neosian adapter" not in plugin.read_text()
    check = host.run("setup", "--check", "--client=opencode", "--client=pi")
    assert check.returncode == 0, check.stdout


def test_an_update_refreshes_antigravity_and_vibe_in_their_native_files(
    binary: Binary,
) -> None:
    """The installed release's refresh reaches the two memory-only clients (A1a):
    Vibe's entry gains only the member it lacks, as a line under its header,
    and Antigravity's file stays byte for byte."""
    host = machine(binary)
    agy = binary.directory / ".gemini" / "config"
    agy.mkdir(parents=True)
    vibe = host.root / "vibe home"
    vibe.mkdir()
    homes = {"VIBE_HOME": str(vibe)}
    result = host.run("setup", "--client=agy", "--client=vibe", "--write", **homes)
    assert result.returncode == 0, result.stdout + result.stderr
    config = vibe / "config.toml"
    config.write_text(config.read_text().replace('transport = "stdio"\n', ""))
    stripped = config.read_text()
    registered = (agy / "mcp_config.json").read_bytes()
    with installation(host, next_patch()) as (running, extra, _):
        env = host.environment(**extra, **homes)
        code, said, notes = terminal([str(running), "update"], env, host.project)
    assert code == 0, said + notes
    assert "Antigravity CLI: current" in said and "Mistral Vibe: updated" in said
    assert "Restart Mistral Vibe to load these changes." in said
    assert (agy / "mcp_config.json").read_bytes() == registered
    assert config.read_text() == stripped.replace(
        '[[mcp_servers]]\nname = "neosian"\n',
        '[[mcp_servers]]\ntransport = "stdio"\nname = "neosian"\n',
    )


@pytest.mark.parametrize("outcome", ["failed", "incomplete"])
def test_a_refresh_that_did_not_finish_is_told_and_the_release_stays(
    binary: Binary, outcome: str
) -> None:
    host = machine(binary)
    result = host.run("setup", "--client=claude-code", "--client=pi", "--write")
    assert result.returncode == 0, result.stdout + result.stderr
    claude = host.home("claude-code")
    display = claude / "neosian-cache/plugin/hooks/display.js"
    display.write_text("// earlier\n")
    newer = next_patch()
    rejects = outcome == "incomplete"
    with installation(host, newer, reject=rejects) as (running, extra, _):
        env = host.environment(**extra, CLAUDE_FAIL="plugin install")
        code, said, notes = terminal([str(running), "update"], env, host.project)
    assert code == 1, said + notes
    log = (host.root / "installed-release.log").read_text()
    assert log == "setup --refresh\n"
    if outcome == "failed":
        assert "Claude Code: failed; nothing was changed" in said
        assert "  hint    fix the cause, then run neosian setup --refresh" in said
    else:
        assert "did not complete the registration refresh (exit 2)" in notes
        assert "hint: run neosian setup --refresh" in notes
    assert display.read_text() == "// earlier\n"
    assert run_in(host, env, str(running), "version").stdout == f"neosian v{newer}\n"


def test_what_neosian_did_not_sign_is_not_installed(binary: Binary) -> None:
    host = machine(binary)
    with installation(host, next_patch()) as (running, extra, files):
        env = host.environment(**extra)
        before = running.read_bytes()
        whole = dict(files)
        (host.root / "foreign").mkdir()
        foreign = Key.make(host.root / "foreign")
        for wrong, why in (
            ({SIGNED: foreign.release(next_patch(), whole)}, "is not signed with"),
            ({SIGNED: b""}, "not signed yet"),
            (dict.fromkeys(ARCHIVES, b"another"), "not the file that was signed"),
        ):
            files.update(whole | wrong)
            result = run_in(host, env, str(running), "update")
            assert result.returncode == 1 and why in result.stderr, result.stderr
            assert running.read_bytes() == before
            assert not (binary.home / "update").exists()


def test_one_that_does_not_start_changes_nothing(binary: Binary) -> None:
    host = machine(binary)
    newer = next_patch()
    with installation(host, newer) as (running, extra, files):
        env = host.environment(**extra)
        before = running.read_bytes()
        files.pop(SIGNED)
        for name in ARCHIVES:
            files[name] = packed(name, "#!/bin/sh\nexit 1\n")
        files[SIGNED] = Key(host.root / "release.pem").release(newer, files)
        result = run_in(host, env, str(running), "update")
        words = f"error: neosian {newer} does not start here; you still have"
        assert result.returncode == 1 and words in result.stderr, result.stderr
        assert running.read_bytes() == before
        said = run_in(host, env, str(running), "version")
        assert said.stdout == f"neosian v{package_version()}\n"


def test_it_updates_by_itself_once_the_agents_are_quiet(binary: Binary) -> None:
    host = machine(binary)
    assert host.run("setup", "--client=pi", "--write").returncode == 0
    newer = next_patch()
    state, busy = binary.home / "update.json", binary.home / "update-busy"

    def updated() -> bool:
        return bool(json.loads(state.read_text())["done"])

    def until(done: Any) -> None:
        deadline = time.monotonic() + 45
        while not done():
            assert time.monotonic() < deadline, sorted(os.listdir(binary.home))
            time.sleep(0.1)

    with installation(host, newer) as (running, extra, _):
        env = host.environment(**extra)

        def neosian(*command: str) -> tuple[int, str, str]:
            return terminal([str(running), *command], env, host.project)

        # Nobody chose it: nothing looks, and it is offered once. An agent that has
        # a terminal does not hear of it.
        offer = "To turn that on, run: neosian update --mode auto"
        env["CLAUDECODE"] = "1"
        assert offer not in neosian("status")[2]
        del env["CLAUDECODE"]
        assert offer in neosian("status")[2]
        assert offer not in neosian("status")[2]
        assert not (binary.home / "update-look").exists()
        assert neosian("update", "--mode", "auto")[0] == 0
        assert neosian("status")[0] == 0
        until(busy.exists)
        # An agent at work keeps it waiting, and its command says so.
        long_ago = time.time() - 3600
        os.utime(busy, (long_ago, long_ago))
        assert run_in(host, env, str(running), "version").returncode == 0
        assert time.time() - busy.stat().st_mtime < 30
        assert not updated()
        os.utime(busy, (long_ago, long_ago))
        until(updated)
        assert not busy.exists()
        log = (host.root / "installed-release.log").read_text()
        assert log == "setup --refresh --json\n"
        # The next command that a person runs says it once.
        code, _, notes = neosian("status")
        words = f"neosian updated itself from {package_version()} to {newer}."
        assert code == 0 and words in notes, notes
        assert words not in neosian("status")[2]


# Where each client keeps neosian's MCP entry (Codex: its `config.toml` table).
REGISTRATIONS = {
    "claude-code": (".claude.json", "mcpServers"),
    "opencode": ("opencode.json", "mcp"),
    "muse-code": ("settings.json", "mcpServers"),
    "cursor": ("mcp.json", "mcpServers"),
    "pi": ("mcp.json", "mcpServers"),
}


def as_2_20_0(host: Machine) -> dict[str, Any]:
    """Every client as 2.20.0 left it: neosian's entry under `neosian-memory`
    and no receipt. Answers each client's entry."""
    entries = {}
    for client, (name, key) in REGISTRATIONS.items():
        path = host.home(client) / name
        document = json.loads(path.read_text())
        entries[client] = document[key][SERVER]
        document[key] = renamed(document[key], SERVER, FORMER)
        path.write_text(json.dumps(document, indent=1))
    config = host.home("codex") / "config.toml"
    config.write_text(
        config.read_text().replace(f"[mcp_servers.{SERVER}]", f"[mcp_servers.{FORMER}]")
    )
    for client in CLIENTS:
        (host.home(client) / RECEIPT).unlink(missing_ok=True)
    return entries


def names(host: Machine) -> dict[str, list[str]]:
    """The names neosian's entry stands under, per client."""
    found = {}
    for client, (name, key) in REGISTRATIONS.items():
        members = json.loads((host.home(client) / name).read_text())[key]
        found[client] = [k for k in members if k in (FORMER, SERVER)]
    text = (host.home("codex") / "config.toml").read_text()
    found["codex"] = [k for k in (FORMER, SERVER) if f"[mcp_servers.{k}]" in text]
    return found


def test_a_new_major_waits_for_its_person_and_moves_every_client(
    binary: Binary,
) -> None:
    """`neosian update` refuses a new major with the command to run and installs
    nothing; the person runs that command. The refresh of the installed release then
    moves every client from the name of 2.20.0 to `neosian`; a second run changes
    nothing, and `setup --undo-rename` puts them back."""
    host = machine(binary)
    host.setup()
    entries = as_2_20_0(host)
    newer = f"{int(package_version().split('.')[0]) + 1}.0.0"
    with installation(host, newer) as (running, extra, _):
        environment = host.environment(**extra)
        before = running.read_bytes()
        refused = run_in(host, environment, str(running), "update")
        assert refused.returncode == 1
        assert refused.stdout == (
            f"not applied ({newer} is a new major); run it yourself:"
            " neosian update --major\n"
        )
        assert running.read_bytes() == before
        assert names(host) == {client: [FORMER] for client in CLIENTS}
        refreshed = run_in(
            host, environment, str(running), "update", "--major", "--json"
        )

    def run(*args: str) -> subprocess.CompletedProcess[str]:
        return run_in(host, environment, str(running), *args)

    assert run("version").stdout == f"neosian v{newer}\n"
    assert refreshed.returncode == 0, refreshed.stdout + refreshed.stderr
    rows = by_client(json.loads(refreshed.stdout)["refresh"])
    assert {c: rows[c]["rename"]["state"] for c in CLIENTS} == dict.fromkeys(
        CLIENTS, "moved"
    )
    assert names(host) == {client: [SERVER] for client in CLIENTS}
    for client, (name, key) in REGISTRATIONS.items():
        document = json.loads((host.home(client) / name).read_text())
        assert document[key][SERVER] == entries[client], client
    assert (host.root / "installed-release.log").read_text() == (
        "setup --refresh --json\n"
    )
    assert len(migrations(host)) == 1

    again = run("setup", "--refresh", "--json")
    assert again.returncode == 0, again.stdout + again.stderr
    rows = by_client(json.loads(again.stdout))
    assert all(rows[c]["rename"]["state"] == "unchanged" for c in CLIENTS if c in rows)
    assert len(migrations(host)) == 1

    back = run("setup", "--undo-rename")
    assert back.returncode == 0, back.stdout + back.stderr
    assert names(host) == {client: [FORMER] for client in CLIENTS}
