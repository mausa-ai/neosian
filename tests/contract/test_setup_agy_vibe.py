"""Antigravity CLI and Mistral Vibe register neosian's memory in their native
files (A1a): one owned `neosian` entry beside everything else, at the user and
the project level, found by its name, refused where it is not neosian's, and
never moved or put back, since no release wrote `neosian-memory` for them."""

from __future__ import annotations

import json
import os
import stat
import subprocess
import tomllib
from pathlib import Path

import pytest

from tests.contract.agy_vibe_support import (
    CLIENTS,
    LABELS,
    LITERAL,
    RECEIPT,
    SERVER,
    Host,
    host,
    tree,
)
from tests.contract.support import Binary

pytestmark = pytest.mark.skipif(os.name == "nt", reason="POSIX paths and modes")
LEVELS = ("user", "project")


def plant(machine: Host, client: str, level: str, text: str | None = None) -> Path:
    path = machine.file(client, level)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(LITERAL[client] if text is None else text)
    return path


def setup(
    machine: Host, client: str, level: str, *extra: str
) -> subprocess.CompletedProcess[str]:
    return machine.run("setup", "--client", client, "--level", level, *extra)


def homes(machine: Host) -> dict[str, bytes]:
    found = {}
    for place in (machine.root / ".gemini", machine.home("vibe"), machine.project):
        found.update({f"{place.name}/{k}": v for k, v in tree(place).items()})
    return found


@pytest.mark.parametrize("level", LEVELS)
@pytest.mark.parametrize("client", CLIENTS)
def test_a_dry_run_changes_nothing_and_an_install_keeps_everything_else(
    binary: Binary, client: str, level: str
) -> None:
    machine = host(binary)
    path = plant(machine, client, level)
    path.chmod(0o640)
    before = homes(machine)

    preview = setup(machine, client, level)
    assert preview.returncode == 0, preview.stdout + preview.stderr
    # Both record since A1b and A1c (test_record_agy.py, test_record_vibe.py).
    assert "not yet available" not in preview.stdout
    trust = client == "vibe" and level == "project"
    assert ("only in a folder" in preview.stdout) == trust
    assert homes(machine) == before

    first = setup(machine, client, level, "--write", "--json")
    assert first.returncode == 0, first.stdout + first.stderr
    row = json.loads(first.stdout)["clients"][0]
    assert row["hooks"]["applied"] is True and "recording" not in row
    assert row["mcp"]["applied"] is True
    entry = machine.entry(client, level)
    assert entry["args"][:3] == ["mcp", "--root", str(machine.binary.home)]
    assert entry["args"][-2:] == ["--actor", f"mcp:{client}"]
    if level == "project":
        assert "--mount" in entry["args"]
    assert stat.S_IMODE(path.stat().st_mode) == 0o640
    if client == "agy":
        assert entry["command"] == str(machine.binary.executable)
        assert entry["disabled"] is False
        document = json.loads(path.read_text())
        del document["mcpServers"][SERVER]
        assert document == json.loads(LITERAL[client])
    else:
        # Vibe splits a string command as a shell does: the space is quoted.
        assert entry["command"] == f"'{machine.binary.executable}'"
        assert entry["transport"] == "stdio"
        text = path.read_text()
        assert text.startswith(LITERAL[client].split("\n# permissions")[0])
        assert text.endswith(
            '\n\n# permissions follow\n[tools.bash]\npermission = "ask"\n'
        )
    assert (machine.home(client) / RECEIPT).is_file()

    written = homes(machine)
    again = setup(machine, client, level, "--write")
    assert again.returncode == 0, again.stdout + again.stderr
    assert homes(machine) == written


@pytest.mark.parametrize("client", CLIENTS)
def test_the_printed_registration_is_the_native_form(
    binary: Binary, client: str
) -> None:
    machine = host(binary)
    printed = machine.run("mcp", "install", "--client", client)
    assert printed.returncode == 0, printed.stderr
    if client == "agy":
        assert json.loads(printed.stdout)["mcpServers"][SERVER]["disabled"] is False
    else:
        [element] = tomllib.loads(printed.stdout)["mcp_servers"]
        assert element["name"] == SERVER and element["transport"] == "stdio"
    assert not machine.file(client).exists()


def test_the_chooser_lists_initialized_client_directories(binary: Binary) -> None:
    import pty

    machine = host(binary)
    primary, secondary = pty.openpty()
    process = subprocess.Popen(
        [str(machine.binary.executable), "setup", "--write"],
        stdin=secondary,
        stdout=secondary,
        stderr=subprocess.PIPE,
        env=machine.environment(),
        cwd=machine.project,
    )
    os.close(secondary)
    os.write(primary, b"\n")
    chunks = []
    while True:
        try:
            chunk = os.read(primary, 4096)
        except OSError:
            break
        if not chunk:
            break
        chunks.append(chunk)
    assert process.wait(timeout=60) == 0
    os.close(primary)
    shown = b"".join(chunks).decode().replace("\r\n", "\n")
    assert "[x] Antigravity CLI   not connected yet\n    [x] Mistral Vibe " in shown
    assert machine.entry("agy") and machine.entry("vibe")


def test_an_executable_on_path_is_not_a_client_and_the_locations_are_honoured(
    binary: Binary,
) -> None:
    machine = host(binary)
    commands = machine.root / "commands"
    commands.mkdir()
    for name in CLIENTS:
        (commands / name).write_text("#!/bin/sh\nexit 3\n")
        (commands / name).chmod(0o700)
    for client in CLIENTS:
        machine.home(client).rmdir()
    path = f"{commands}{os.pathsep}/usr/bin{os.pathsep}/bin"
    found = machine.run("setup", "--json", PATH=path)
    assert found.returncode == 1
    searched = {row["client"]: row for row in json.loads(found.stdout)["searched"]}
    assert searched["vibe"]["directory"] == str(machine.home("vibe"))
    assert searched["agy"]["directory"] == str(machine.home("agy"))
    assert not searched["agy"]["installed"] and not searched["vibe"]["installed"]

    elsewhere = machine.root / "antigravity config"
    elsewhere.mkdir()
    at = machine.run("setup", "--client", "agy", "--at", f"agy={elsewhere}", "--write")
    assert at.returncode == 0, at.stdout + at.stderr
    assert json.loads((elsewhere / "mcp_config.json").read_text())["mcpServers"][SERVER]
    assert not machine.home("agy").exists()


@pytest.mark.parametrize("level", LEVELS)
@pytest.mark.parametrize("client", CLIENTS)
def test_a_neosian_entry_that_is_not_ours_is_refused(
    binary: Binary, client: str, level: str
) -> None:
    machine = host(binary)
    if client == "agy":
        document = json.loads(LITERAL[client])
        # Another installation's neosian, never recorded as written here.
        document["mcpServers"][SERVER] = {
            "command": "/opt/neosian/neosian",
            "args": ["mcp"],
        }
        text = json.dumps(document, indent=2) + "\n"
    else:
        text = LITERAL[client] + (
            '\n[[mcp_servers]]\nname = "neosian"\ntransport = "stdio"\n'
            'command = "/opt/neosian/neosian"\nargs = ["mcp"]\n'
        )
    path = plant(machine, client, level, text)
    result = setup(machine, client, level, "--write")
    assert result.returncode == 1
    assert "taken by another server" in result.stdout
    assert path.read_text() == text
    assert not (machine.home(client) / RECEIPT).exists()

    dual = text.replace("/opt/neosian/neosian", "/x").replace(
        f'"{SERVER}"', '"neosian-memory"'
    )
    plant(machine, client, level, dual)
    refused = setup(machine, client, level, "--write")
    assert refused.returncode == 1
    assert "registers neosian-memory" in refused.stdout
    assert path.read_text() == dual


@pytest.mark.parametrize(
    "client,text,reason",
    [
        ("agy", '{"mcpServers": [', "not valid JSON"),
        ("agy", '{"mcpServers": []}', "not a JSON object"),
        ("vibe", "[[mcp_servers]\n", "does not parse as TOML"),
        ("vibe", 'mcp_servers = [{ name = "linear", url = "u" }]\n', "form"),
        ("vibe", '[mcp_servers.neosian]\ncommand = "neosian"\n', "not written as"),
        (
            "vibe",
            '[[mcp_servers]]\nname = "neosian"\ncommand = "a"\n\n'
            '[[mcp_servers]]\nname = "neosian"\ncommand = "b"\n',
            "two [[mcp_servers]] entries are named neosian",
        ),
    ],
)
def test_a_file_neosian_cannot_edit_is_refused_with_nothing_written(
    binary: Binary, client: str, text: str, reason: str
) -> None:
    machine = host(binary)
    path = plant(machine, client, "user", text)
    before = homes(machine)
    result = setup(machine, client, "user", "--write", "--json")
    assert result.returncode == 1
    assert reason in json.loads(result.stdout)["clients"][0]["mcp"]["error"]
    assert homes(machine) == before and path.read_text() == text


def test_the_vibe_entry_is_found_by_its_name_wherever_it_stands(binary: Binary) -> None:
    machine = host(binary)
    first = '[[mcp_servers]]\nname = "first"\ncommand = "a"\n'
    path = plant(machine, "vibe", "user", first)
    assert setup(machine, "vibe", "user", "--write").returncode == 0
    after = '\n[[mcp_servers]]\nname = "last"  # mine\ncommand = "python3"\n'
    path.write_text(path.read_text() + after)
    other = machine.root / "another store"
    moved = machine.run("setup", "--client", "vibe", "--root", str(other), "--write")
    assert moved.returncode == 0, moved.stdout + moved.stderr
    text = path.read_text()
    assert text.startswith(first + '\n[[mcp_servers]]\nname = "neosian"\n')
    assert text.endswith(after)
    assert [s["name"] for s in tomllib.loads(text)["mcp_servers"]] == [
        "first",
        SERVER,
        "last",
    ]
    assert machine.entry("vibe")["args"][2] == str(other)
    status = json.loads(machine.run("status", "--json").stdout)
    [vibe] = [c for c in status["clients"] if c["client"] == "vibe"]
    assert vibe["mcp_registered"] and vibe["name"] == SERVER


@pytest.mark.parametrize("client", CLIENTS)
def test_a_user_install_moves_only_our_project_entry(
    binary: Binary, client: str
) -> None:
    machine = host(binary)
    project = plant(machine, client, "project")
    first = setup(machine, client, "project", "--write")
    assert first.returncode == 0, first.stdout + first.stderr
    assert machine.entry(client, "project")
    user = setup(machine, client, "user", "--write", "--json")
    assert user.returncode == 0, user.stdout + user.stderr
    assert json.loads(user.stdout)["clients"][0]["mcp"]["displaced"] == str(project)
    assert project.read_text() == LITERAL[client]
    assert machine.entry(client, "user")


@pytest.mark.skipif(hasattr(os, "geteuid") and os.geteuid() == 0, reason="root writes")
@pytest.mark.parametrize("client", CLIENTS)
def test_a_failed_receipt_puts_the_registration_back(
    binary: Binary, client: str
) -> None:
    machine = host(binary)
    path = plant(machine, client, "project")
    path.chmod(0o640)
    machine.home(client).chmod(0o500)
    try:
        result = setup(machine, client, "project", "--write", "--json")
    finally:
        machine.home(client).chmod(0o700)
    assert result.returncode == 1
    error = json.loads(result.stdout)["clients"][0]["mcp"]["error"]
    assert RECEIPT in error and "nothing this run wrote was kept" in error
    assert path.read_text() == LITERAL[client]
    assert stat.S_IMODE(path.stat().st_mode) == 0o640
    plant(machine, client, "project").unlink()
    path.parent.rmdir()
    machine.home(client).chmod(0o500)
    try:
        fresh = setup(machine, client, "project", "--write")
    finally:
        machine.home(client).chmod(0o700)
    assert fresh.returncode == 1
    assert not path.parent.exists()


@pytest.mark.parametrize("client", CLIENTS)
def test_a_fresh_entry_has_no_move_to_put_back(binary: Binary, client: str) -> None:
    machine = host(binary)
    plant(machine, client, "user")
    assert setup(machine, client, "user", "--write").returncode == 0
    before = homes(machine)
    undo = machine.run("setup", "--undo-rename")
    assert undo.returncode == 0, undo.stdout + undo.stderr
    assert f"{LABELS[client]} stays on neosian" in undo.stdout
    only = machine.run("setup", "--undo-rename", client, "--json")
    assert only.returncode == 0
    [row] = json.loads(only.stdout)["clients"]
    assert "back" not in row and row["stays"]
    assert homes(machine) == before
    refresh = machine.run("setup", "--refresh", "--rename", "--json")
    assert refresh.returncode == 0, refresh.stdout
    assert homes(machine) == before


@pytest.mark.parametrize("client", CLIENTS)
def test_a_credential_is_not_claimed_for_these_clients(
    binary: Binary, client: str
) -> None:
    machine = host(binary)
    url = "http://127.0.0.1:9"
    result = machine.run(
        "setup",
        "--client",
        client,
        "--url",
        url,
        "--write",
        "--json",
        NEOSIAN_CLIENT_TOKEN="contract-token",
    )
    assert result.returncode == 1
    error = json.loads(result.stdout)["clients"][0]["mcp"]["error"]
    assert "NEOSIAN_CLIENT_TOKEN would not reach neosian" in error
    assert "contract-token" not in result.stdout + result.stderr
    assert not machine.file(client).exists()


def test_status_and_the_check_report_memory_and_recording(binary: Binary) -> None:
    machine = host(binary)
    for client in CLIENTS:
        assert setup(machine, client, "user", "--write").returncode == 0
    status = json.loads(machine.run("status", "--json").stdout)
    found = {c["client"]: c for c in status["clients"] if c["client"] in CLIENTS}
    for client in CLIENTS:
        assert found[client]["mcp_registered"] is True
        assert found[client]["level"] == "user"
        assert found[client]["registrations"]["mcp"]["executable"]["matches_selected"]
        assert found[client]["hooks_present"] is True
        assert "recording" not in found[client]
    check = machine.run("setup", "--check", "--client", "agy", "--client", "vibe")
    assert check.returncode == 0, check.stdout + check.stderr
    assert "not yet available" not in check.stdout


@pytest.mark.parametrize("client", CLIENTS)
def test_refresh_keeps_selectors_and_installs_nothing_new(
    binary: Binary, client: str
) -> None:
    machine = host(binary)
    store = machine.root / "a store"
    nothing = machine.run("setup", "--refresh", "--json")
    assert nothing.returncode == 0
    assert client not in {c["client"] for c in json.loads(nothing.stdout)["clients"]}
    assert not machine.file(client).exists()

    plant(machine, client, "user")
    installed = machine.run(
        "mcp",
        "install",
        "--client",
        client,
        "--root",
        str(store),
        "--mount",
        "scope=team:a,path=team",
        "--actor",
        "cli:me",
        "--write",
    )
    assert installed.returncode == 0, installed.stderr
    entry = machine.entry(client)
    before = homes(machine)
    report = machine.run("setup", "--refresh", "--json")
    assert report.returncode == 0, report.stdout
    [row] = [c for c in json.loads(report.stdout)["clients"] if c["client"] == client]
    assert row["result"] == "current" and row["parts"][0]["action"] == "unchanged"
    assert homes(machine) == before and machine.entry(client) == entry


def test_refresh_adds_only_a_missing_member_and_never_edits_a_project_file(
    binary: Binary,
) -> None:
    machine = host(binary)
    user, project = plant(machine, "vibe", "user"), plant(machine, "vibe", "project")
    assert setup(machine, "vibe", "user", "--write").returncode == 0
    # The memory half alone at the project level: one recording level per client.
    level = ("mcp", "install", "--client", "vibe", "--level", "project", "--write")
    assert machine.run(*level).returncode == 0
    ours = '[[mcp_servers]]\nname = "neosian"\n'
    for path in (user, project):
        path.write_text(path.read_text().replace('transport = "stdio"\n', "", 1))
    stripped = {path: path.read_text() for path in (user, project)}
    result = machine.run("setup", "--refresh", "--json")
    assert result.returncode == 0, result.stdout + result.stderr
    report = json.loads(result.stdout)
    [row] = [c for c in report["clients"] if c["client"] == "vibe"]
    assert row["result"] == "updated" and row["changed"] == [str(user)]
    assert {
        "client": "vibe",
        "label": "Mistral Vibe",
        "kind": "mcp",
        "path": str(project),
    } in report["project"]
    assert project.read_text() == stripped[project]
    assert user.read_text() == stripped[user].replace(
        ours, '[[mcp_servers]]\ntransport = "stdio"\nname = "neosian"\n'
    )
