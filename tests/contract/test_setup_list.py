"""The list of agents in `neosian setup --write`: a person ticks it in a terminal, it
remembers what stayed unticked, and an agent has to name what it connects."""

from __future__ import annotations

import json
import re
from typing import Any

import pytest

from tests.contract.support import AGENTS, Binary
from tests.contract.test_login_output import terminal, unix

DOWN, SPACE, ENTER = "\x1b[B", " ", "\r"
READY = "q cancels"


@pytest.fixture
def agents(binary: Binary) -> Binary:
    """Three agents that setup connects by writing their files."""
    for folder in (".config/opencode", ".cursor", ".pi/agent"):
        (binary.directory / folder).mkdir(parents=True)
    return binary


def pick(
    binary: Binary, *keys: str, extra: dict[str, str] | None = None
) -> tuple[int, str]:
    """Press the keys one after another, each once the list is drawn again."""
    env = {**binary.environment(), "TERM": "xterm-256color", **(extra or {})}
    return terminal(binary, ["setup", "--write"], env, [(READY, key) for key in keys])


def connected(binary: Binary) -> list[str]:
    doctor = binary.run("doctor", "--json", "--offline")
    checks: list[dict[str, Any]] = json.loads(doctor.stdout)["checks"]
    off = {row["summary"] for row in checks if row.get("code") == "agent_unticked"}
    left = {name for name in NAMES if any(row.startswith(name) for row in off)}
    # What a person left out is off, and nothing that needs attention.
    assert not any("needs attention" in row["summary"] for row in checks), checks
    return [name for name in NAMES if name not in left]


NAMES = ("OpenCode", "Cursor", "Pi")


@unix
def test_arrows_and_space_choose_what_is_connected_and_it_is_remembered(
    agents: Binary,
) -> None:
    code, shown = pick(agents, DOWN, SPACE, ENTER)
    assert code == 0, shown
    assert connected(agents) == ["OpenCode", "Pi"]
    assert not (agents.directory / ".cursor/mcp.json").exists()
    # The next list starts from there, and Enter by itself keeps it.
    code, shown = pick(agents, ENTER)
    assert code == 0, shown
    boxes = re.findall(r"\d\. \[([ x])\] (\w+)", shown)[: len(NAMES)]
    assert boxes == [("x", "OpenCode"), (" ", "Cursor"), ("x", "Pi")]
    assert not (agents.directory / ".cursor/mcp.json").exists()
    # Naming it connects it, and it is ticked from then on.
    named = agents.run("setup", "--client", "cursor", "--write")
    assert named.returncode == 0, named.stderr
    assert connected(agents) == list(NAMES)
    assert "[ ]" not in pick(agents, "q")[1]


@unix
@pytest.mark.parametrize("terminal_name", ["dumb", ""])
def test_a_terminal_without_a_cursor_takes_numbers(
    agents: Binary, terminal_name: str
) -> None:
    # A space is no answer; the numbers and then an empty line are.
    code, shown = pick(agents, " \n", "2\n", "\n", extra={"TERM": terminal_name})
    assert code == 0, shown
    assert "Enter numbers from the list." in shown
    assert connected(agents) == ["OpenCode", "Pi"]


@unix
@pytest.mark.parametrize("key", ["q", "\x1b"])
def test_leaving_the_list_writes_nothing(agents: Binary, key: str) -> None:
    before = sorted(agents.directory.rglob("*"))
    code, shown = pick(agents, SPACE, key)
    assert code == 1 and "ancelled" in shown, shown
    assert sorted(agents.directory.rglob("*")) == before


@unix
@pytest.mark.parametrize("variable", AGENTS)
def test_an_agent_with_a_terminal_names_what_it_connects(
    agents: Binary, variable: str
) -> None:
    env = {**agents.environment(), "TERM": "xterm-256color", variable: "1"}
    code, shown = terminal(agents, ["setup", "--write"], env, [])
    assert code == 2 and "--client" in shown and READY not in shown, shown
    command = ["setup", "--write", "--client", "pi"]
    code, shown = terminal(agents, command, env, [])
    assert code == 0, shown
