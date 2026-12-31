"""An update replaces the program while another neosian runs. Linux then names
the running one `PATH (deleted)`, and 3.7.0 saved that name with the agents."""

from __future__ import annotations

import json
import os
import shutil
from pathlib import Path
from typing import Any

import pytest

from tests.contract.refresh_support import HOMES, Machine, by_client, machine
from tests.contract.support import Binary
from tests.contract.test_login_output import clients, login_host, terminal
from tests.contract.test_machine_login import TRUST

pytestmark = pytest.mark.skipif(os.name == "nt", reason="POSIX client CLI doubles")
FILES = {
    "claude-code": "settings.json",
    "codex": "hooks.json",
    "cursor": "hooks.json",
    "opencode": "plugins/neosian-record.js",
}


def installed(binary: Binary) -> Path:
    program = binary.directory / "bin" / "neosian"
    program.parent.mkdir()
    shutil.copy2(binary.executable, program)
    return program


def recorded(document: dict[str, Any]) -> dict[str, list[str]]:
    """Each event's `record` commands."""
    return {
        event: [
            hook["command"]
            for group in groups
            for hook in [group, *group.get("hooks", [])]
            if " record" in hook.get("command", "")
        ]
        for event, groups in document["hooks"].items()
    }


def break_paths(host: Machine, program: Path) -> int:
    """Write the program's path as a neosian before 3.7.1 could save it."""
    changed = 0
    for home in HOMES:
        for path in host.home(home).rglob("*"):
            if not path.is_file() or path.suffix not in (".json", ".toml", ".js"):
                continue
            text = path.read_text()
            broken = text.replace(f"{program} record", f"'{program} (deleted)' record")
            broken = broken.replace(f'{program}"', f'{program} (deleted)"')
            changed += broken != text
            path.write_text(broken)
    return changed


def test_setup_replaces_a_path_saved_with_the_mark(binary: Binary) -> None:
    program = installed(binary)
    host = machine(Binary(program, binary.directory))
    host.setup()
    assert break_paths(host, program) >= 6

    parts = by_client(host.refresh())
    for client in FILES:
        reasons = [part["reason"] or "" for part in parts[client]["parts"]]
        assert any("run neosian setup --write" in why for why in reasons), reasons

    repaired = host.run("setup", "--write", "--yes")
    assert repaired.returncode == 0, repaired.stdout + repaired.stderr
    for client, name in FILES.items():
        text = (host.home(client) / name).read_text()
        assert "(deleted)" not in text, (client, text)
        if name.endswith(".json"):
            for event, commands in recorded(json.loads(text)).items():
                assert len(commands) == 1, (client, event, commands)


def test_an_update_during_a_login_leaves_paths_that_run(binary: Binary) -> None:
    program = installed(binary)

    def update() -> None:
        fresh = program.with_name("fresh")
        shutil.copy2(binary.executable, fresh)
        fresh.replace(program)

    env = {**TRUST, **clients(binary, True), "TERM": "xterm"}
    with login_host() as (_, url):
        code, text = terminal(
            Binary(program, binary.directory),
            ["login", "--host", url, "--workspace", "none"],
            env,
            [("Approve this machine", "")],
            meanwhile=update,
        )
    assert code == 0, text
    cursor = binary.directory / ".cursor"
    servers = json.loads((cursor / "mcp.json").read_text())["mcpServers"]
    assert servers["neosian"]["command"] == str(program)
    for commands in recorded(json.loads((cursor / "hooks.json").read_text())).values():
        assert [command.split(" record")[0] for command in commands] == [str(program)]
