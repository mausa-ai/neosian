"""An agent that waits for its person is open, in clients where nothing listens."""

from __future__ import annotations

import queue
import subprocess
from collections.abc import Iterator

import pytest

from tests.contract.chat_support import ChatHost, chat_host, signed_in
from tests.contract.support import Binary
from tests.contract.test_machine_login import TRUST

pytestmark = pytest.mark.contract


CHILD = {"NEOSIAN_HARNESS_CHILD": "1"}


@pytest.fixture
def host() -> Iterator[ChatHost]:
    with chat_host() as found:
        yield found


@pytest.mark.parametrize("only", [(), ("--tools", "chat")])
@pytest.mark.parametrize("client", ["agy", "claude-code"])
def test_the_server_of_the_tools_says_that_its_client_is_open(
    binary: Binary, host: ChatHost, client: str, only: tuple[str, ...]
) -> None:
    signed_in(binary, host)
    looks(host)
    for child, says in ((False, client == "agy"), (True, False)):
        process = subprocess.Popen(
            [str(binary.executable), "mcp", "--actor", f"mcp:{client}", *only],
            cwd=binary.directory,
            env={**binary.environment(), **TRUST, **(CHILD if child else {})},
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
        )
        try:
            # Nobody asks it anything.
            found = looks(host, 10 if says else 2)
        finally:
            process.communicate(timeout=10)
        assert process.returncode == 0
        place = f"agent={client}&project={binary.directory.name}"
        assert found == ([f"limit=1&{place}"] if says else [])


def looks(host: ChatHost, seconds: float = 0.1) -> list[str]:
    try:
        return [host.looks.get(timeout=seconds)]
    except queue.Empty:
        return []
