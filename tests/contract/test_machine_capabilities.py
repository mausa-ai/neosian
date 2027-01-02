"""The capability statement on the machine document request (DESIGN §40.54
item 18): only `GET {machine_endpoint}` carries it, and a changed value
fetches the document without the ETag kept for the earlier one."""

from __future__ import annotations

import json
import re
import tomllib

from tests.contract.profile_support import run
from tests.contract.support import Binary
from tests.contract.test_machine_login import (
    CAPABILITIES,
    SECRET,
    TRUST,
    Host,
    headless,
    host_server,
    record,
)

ENV = {**TRUST, "NEOSIAN_LOGIN_TOKEN": SECRET}
VALUE = CAPABILITIES
LINE = f'capabilities = "{VALUE}"\n'


def machine(
    host: Host, since: int = 0
) -> list[tuple[str, str, str | None, str | None]]:
    return [seen for seen in host.seen[since:] if seen[1] == "/machine"]


def edit(binary: Binary, change: str, to: str) -> None:
    state = binary.home / "login" / "state.toml"
    text = state.read_text()
    edited = re.sub(change, to, text, count=1, flags=re.MULTILINE)
    assert edited != text
    state.write_text(edited)


def due(binary: Binary) -> None:
    """The refresh interval has elapsed, without waiting for it."""
    edit(binary, r'^refreshed_at = ".*"$', 'refreshed_at = "2000-01-01T00:00:00Z"')


def saved(binary: Binary) -> dict[str, object]:
    return tomllib.loads((binary.home / "login" / "state.toml").read_text())


def test_only_the_machine_document_request_states_capabilities(
    binary: Binary,
) -> None:
    with host_server() as host:
        host.create = True
        first = run(
            binary,
            "login",
            "--host",
            host.url + "/host",
            "--workspace",
            "none",
            "--json",
            env=TRUST,
        )
        assert first.returncode == 0, first.stderr
        assert run(binary, "memory", "view", "/project", env=ENV).returncode == 0
        refreshed = run(binary, "login", "--refresh", "--json", env=ENV)
        assert json.loads(refreshed.stdout)["updated"] is False
        assert machine(host)[-1] == ("GET", "/machine", VALUE, '"1"')
        due(binary)
        assert record(binary, SECRET, "SessionStart").returncode == 0
        due(binary)
        assert run(binary, "mcp", "--actor", "mcp:contract", env=ENV).returncode == 0
        project = binary.directory / "created"
        project.mkdir()
        created = headless(
            binary, host, SECRET, "--workspace", "new", "--project", str(project)
        )
        assert created.returncode == 0, created.stdout
        assert json.loads(created.stdout)["project"]["profile"] == "created"
        assert run(binary, "logout", "--json", env=ENV).returncode == 0
        # first login, refresh, SessionStart, MCP start, login and its re-fetch
        assert len(machine(host)) == 6
        assert all(seen[0] == "GET" and seen[2] == VALUE for seen in machine(host))
        others = [seen for seen in host.seen if seen[1] != "/machine"]
        assert {seen[1].split("/v1/")[0] for seen in others} == {
            "/host",
            "/device",
            "/token",
            "/workspaces",
            "/logout",
            "/state",
        }
        assert [seen for seen in others if seen[2] is not None] == []


def test_a_changed_value_fetches_the_document_without_the_old_etag(
    binary: Binary,
) -> None:
    with host_server() as host:
        assert headless(binary, host).returncode == 0
        assert machine(host) == [("GET", "/machine", VALUE, None)]
        assert (saved(binary)["capabilities"], saved(binary)["etag"]) == (VALUE, '"1"')
        # A different value under the same ETag, then a state written before
        # the value was kept under an ETag the host no longer sends.
        for seed, etag in (('capabilities = "turn_records=1"\n', '"1"'), ("", '"2"')):
            edit(binary, f"^{re.escape(LINE)}", seed)
            host.etag = etag
            host.label = f"Workspace {etag}"
            before = len(host.seen)
            kept = (binary.home / "login" / "state.toml").read_bytes()
            host.failures = 1
            assert run(binary, "login", "--refresh", env=ENV).returncode == 1
            assert (binary.home / "login" / "state.toml").read_bytes() == kept
            refreshed = run(binary, "login", "--refresh", "--json", env=ENV)
            assert json.loads(refreshed.stdout)["updated"] is True, refreshed.stdout
            assert [seen[3] for seen in machine(host, before)] == [None, None]
            assert (saved(binary)["capabilities"], saved(binary)["etag"]) == (
                VALUE,
                etag,
            )
            shown = run(binary, "profile", "show", "personal", "--json", env=ENV)
            assert json.loads(shown.stdout)["definition"]["name"] == host.label
            again = run(binary, "login", "--refresh", "--json", env=ENV)
            assert json.loads(again.stdout)["updated"] is False
            assert machine(host)[-1] == ("GET", "/machine", VALUE, etag)


def test_tool_capture_needs_scoped_records_and_honors_opt_out(binary: Binary) -> None:
    with host_server() as host:
        host.tool_fields = True
        host.notice = "Shared capture saves prompts, replies, tool inputs and outputs."
        first = headless(binary, host)
        assert first.returncode == 0 and host.notice in first.stderr
        assert json.loads(first.stdout)["capture"] == "off"
        assert sum(path == "/state/v1/capabilities" for path, *_ in host.calls) == 1

        host.turn_records = True
        refreshed = run(binary, "login", "--refresh", "--json", env=ENV)
        assert refreshed.returncode == 0 and host.notice in refreshed.stderr
        assert json.loads(refreshed.stdout)["capture"] == "per_profile"
        assert machine(host)[-1] == ("GET", "/machine", VALUE, None)
        installed = tomllib.loads((binary.home / "profiles/personal.toml").read_text())
        assert installed["capture"]["mode"] == "shared"
        assert installed["capture"]["fields"] == [
            "prompt",
            "assistant",
            "tool_inputs",
            "tool_outputs",
        ]

        disabled = run(
            binary, "login", "--refresh", "--capture", "off", "--json", env=ENV
        )
        assert (
            disabled.returncode == 0 and json.loads(disabled.stdout)["capture"] == "off"
        )
        assert host.calls[-1][0] == "/machine"


def test_automatic_upgrade_does_not_enable_tool_capture(binary: Binary) -> None:
    with host_server() as host:
        assert headless(binary, host).returncode == 0
        edit(binary, f"^{re.escape(LINE)}", 'capabilities = "turn_records=1"\n')
        host.tool_fields = host.turn_records = True
        due(binary)
        assert record(binary, SECRET, "SessionStart").returncode == 0
        assert saved(binary)["notice"] == ""
        installed = tomllib.loads((binary.home / "profiles/personal.toml").read_text())
        assert installed["capture"]["mode"] == "off"
        refreshed = run(binary, "login", "--refresh", "--json", env=ENV)
        assert refreshed.returncode == 0 and host.notice in refreshed.stderr
        assert json.loads(refreshed.stdout)["capture"] == "per_profile"


def test_an_update_that_records_no_more_does_not_pause_recording(
    binary: Binary,
) -> None:
    with host_server() as host:
        host.tool_fields = host.turn_records = True
        assert headless(binary, host).returncode == 0
        released = 'capabilities = "turn_records=1, hosted_capture=1"\n'
        edit(binary, f"^{re.escape(LINE)}", released)
        due(binary)
        assert record(binary, SECRET, "SessionStart").returncode == 0
        assert saved(binary)["capabilities"] == VALUE
        assert saved(binary)["notice"] == host.notice
        installed = tomllib.loads((binary.home / "profiles/personal.toml").read_text())
        assert installed["capture"]["mode"] == "shared"
