"""Antigravity CLI and Mistral Vibe homes in a disposable machine, with literal
native files: no real client, account or configuration is involved."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import tomllib
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from tests.contract.support import Binary

CLIENTS = ("agy", "vibe")
LABELS = {"agy": "Antigravity CLI", "vibe": "Mistral Vibe"}
SERVER = "neosian"
RECEIPT = "neosian-registrations.json"

# Antigravity's `mcp_config.json` as neosian writes JSON (two spaces), with a
# server and a member of the person's own.
AGY = """\
{
  "mcpServers": {
    "sqlite": {
      "command": "node",
      "args": [
        "/usr/local/bin/sqlite-mcp-server.js"
      ],
      "env": {
        "SQLITE_DB_PATH": "/var/data/app.db"
      },
      "disabled": true
    }
  },
  "theme": "dark"
}
"""

# Vibe's `config.toml` with comments, another server and its subtable, and a
# table after the servers.
VIBE = """\
# my Vibe settings
active_model = "devstral"  # the default

[[mcp_servers]]
name = "linear"  # remote
transport = "streamable-http"
url = "https://mcp.linear.app/mcp"

[mcp_servers.auth]
type = "oauth"
scopes = ["read"]

# permissions follow
[tools.bash]
permission = "ask"
"""

LITERAL = {"agy": AGY, "vibe": VIBE}


@dataclass(frozen=True)
class Host:
    """A machine whose neosian executable lives in a directory with a space."""

    binary: Binary
    project: Path

    @property
    def root(self) -> Path:
        return self.binary.directory

    def home(self, client: str) -> Path:
        if client == "agy":
            return self.root / ".gemini" / "config"
        return self.root / "vibe home"

    def file(self, client: str, level: str = "user") -> Path:
        if level == "user":
            name = "mcp_config.json" if client == "agy" else "config.toml"
            return self.home(client) / name
        if client == "agy":
            return self.project / ".agents" / "mcp_config.json"
        return self.project / ".vibe" / "config.toml"

    def environment(self, **extra: str) -> dict[str, str]:
        return {
            **self.binary.environment(),
            "PATH": os.pathsep.join(["/usr/bin", "/bin"]),
            "VIBE_HOME": str(self.home("vibe")),
            **extra,
        }

    def run(
        self, *args: str, cwd: Path | None = None, **extra: str
    ) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [str(self.binary.executable), *args],
            cwd=cwd or self.project,
            env=self.environment(**extra),
            capture_output=True,
            text=True,
            timeout=60,
            check=False,
        )

    def entry(self, client: str, level: str = "user") -> Any:
        """neosian's entry as the client reads it, or None."""
        path = self.file(client, level)
        if not path.exists() or not path.read_text().strip():
            return None
        if client == "agy":
            return json.loads(path.read_text())["mcpServers"].get(SERVER)
        servers = tomllib.loads(path.read_text()).get("mcp_servers", [])
        named = [s for s in servers if s.get("name") == SERVER]
        assert len(named) <= 1, servers
        return named[0] if named else None


def host(binary: Binary) -> Host:
    spaced = binary.directory / "my bin" / "neosian"
    spaced.parent.mkdir()
    shutil.copy2(binary.executable, spaced)
    project = binary.directory / "work" / "project"
    project.mkdir(parents=True)
    machine = Host(Binary(spaced, binary.directory), project)
    for client in CLIENTS:
        machine.home(client).mkdir(parents=True)
    return machine


def tree(directory: Path) -> dict[str, bytes]:
    """Every file below `directory` with its bytes."""
    return {
        str(path.relative_to(directory)): path.read_bytes()
        for path in sorted(directory.rglob("*"))
        if path.is_file() and not path.name.endswith(".lock")
    }
