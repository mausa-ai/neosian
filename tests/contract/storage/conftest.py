"""Disposable local backends or explicitly selected external HTTP test servers."""

from __future__ import annotations

import os
from collections.abc import Callable, Iterator
from contextlib import ExitStack
from uuid import uuid4

import pytest

from tests.contract.schema import OPENAPI, validate_schema
from tests.contract.storage.support import Storage, refused
from tests.contract.support import ROOT, Binary, Server, executable, passed, serve


@pytest.hookimpl(hookwrapper=True)
def pytest_runtest_makereport(
    item: pytest.Item, call: pytest.CallInfo[None]
) -> Iterator[None]:
    """On the reference fixtures the records profile verifies every case:
    a skip there is a failure, so the profile cannot pass by leaving cases
    out. An external service may still lack other optional capabilities."""
    del call
    outcome = yield
    report = outcome.get_result()  # type: ignore[attr-defined]
    config = item.config
    if (
        report.skipped
        and config.getoption("storage_profile") == "records"
        and config.getoption("storage_backend") != "http"
    ):
        report.outcome = "failed"
        report.longrepr = (
            "the records profile skips nothing on the reference fixtures:"
            f" {report.longrepr}"
        )


@pytest.fixture(scope="session")
def endpoints(
    pytestconfig: pytest.Config, tmp_path_factory: pytest.TempPathFactory
) -> Iterator[tuple[Server, Server]]:
    backend = pytestconfig.getoption("storage_backend")
    if backend == "http":
        url = os.environ.get("NEOSIAN_TEST_SERVER_URL", "")
        token = os.environ.get("NEOSIAN_TEST_SERVER_TOKEN", "")
        assert (
            url and token
        ), "set NEOSIAN_TEST_SERVER_URL and NEOSIAN_TEST_SERVER_TOKEN"
        primary = Server(url.rstrip("/"), token)
        peer_url = os.environ.get("NEOSIAN_TEST_SERVER_PEER_URL", url)
        yield primary, Server(peer_url.rstrip("/"), token)
        return
    # Only the records profile provisions turn records, so the default runs
    # keep exercising a store without them.
    records = pytestconfig.getoption("storage_profile") == "records"
    binary = Binary(executable(), tmp_path_factory.mktemp("storage-contract"))
    if records and backend == "file":
        binary.home.mkdir(parents=True)
        enabled = binary.run("records", "enable", "--root", str(binary.home))
        assert enabled.returncode == 0, enabled.stderr
    with ExitStack() as stack:
        dsn = schema = None
        if backend == "postgres":
            import psycopg
            from psycopg import sql

            dsn = os.environ.get("NEOSIAN_TEST_POSTGRES_DSN", "")
            assert dsn, "set NEOSIAN_TEST_POSTGRES_DSN for --storage-backend=postgres"
            schema = "neosian_contract_" + uuid4().hex
            connection = stack.enter_context(psycopg.connect(dsn, autocommit=True))
            # The fixture owns this new schema. The server never applies DDL.
            connection.execute(
                sql.SQL("CREATE SCHEMA {}").format(sql.Identifier(schema))
            )
            stack.callback(
                connection.execute,
                sql.SQL("DROP SCHEMA {} CASCADE").format(sql.Identifier(schema)),
            )
            ddl = (ROOT / "assets/sql/postgres.sql").read_text(encoding="utf-8")
            ddl = ddl.replace("{{schema}}", '"' + schema + '"').replace(
                "{{version}}", "4"
            )
            connection.execute(ddl)
            extension = (ROOT / "assets/sql/changes-postgres.sql").read_text(
                encoding="utf-8"
            )
            connection.execute(
                extension.replace("{{schema}}", chr(34) + schema + chr(34))
            )
            if records:
                # Records extension 1, installed before either server starts.
                layout = (ROOT / "assets/sql/records-postgres.sql").read_text(
                    encoding="utf-8"
                )
                connection.execute(
                    layout.replace("{{schema}}", chr(34) + schema + chr(34))
                )
        primary = stack.enter_context(serve(binary, postgres_dsn=dsn, schema=schema))
        peer = stack.enter_context(serve(binary, postgres_dsn=dsn, schema=schema))
        yield primary, peer


@pytest.fixture(scope="session")
def storage_profile(
    endpoints: tuple[Server, Server], pytestconfig: pytest.Config
) -> tuple[dict[str, object], bool]:
    server, peer = endpoints
    reply = server.request("/v1/capabilities", method="GET")
    assert reply.status == 200
    schema = OPENAPI["paths"]["/v1/capabilities"]["get"]["responses"]["200"]["content"][
        "application/json"
    ]["schema"]
    validate_schema(schema, reply.body)
    capabilities = reply.body
    peer_reply = peer.request("/v1/capabilities", method="GET")
    assert peer_reply.status == 200
    validate_schema(schema, peer_reply.body)
    for key in (
        "wire_version",
        "client",
        "supports_optimistic_concurrency",
        "pageable",
        "erasable",
    ):
        assert peer_reply.body[key] == capabilities[key], f"peer differs on {key}"
    portability = server.request("/v1/store/scopes", {})
    portable = portability.status == 200
    if not portable:
        refused(portability, "agent_configuration_error")
    profile = pytestconfig.getoption("storage_profile")
    if profile in ("full", "records"):
        for capability in ("supports_optimistic_concurrency", "pageable", "erasable"):
            assert (
                capabilities[capability] is True
            ), f"{profile} profile requires {capability}"
        assert portable, f"{profile} profile requires whole-store portability"
    if profile == "records":
        # The records profile is the full profile plus turn records version 1:
        # a service that does not declare it fails here and skips nothing.
        for name, reply_body in (("primary", capabilities), ("peer", peer_reply.body)):
            assert reply_body.get("turn_records") == {
                "version": 1
            }, f"records profile requires turn_records version 1 on the {name}"
    return capabilities, portable


@pytest.fixture(scope="session")
def between(pytestconfig: pytest.Config) -> Iterator[Callable[[str], None]]:
    """The Postgres fixture stamps a whole turn in the server and a sealed
    turn in the database: wait for the database before sealing after one."""
    if pytestconfig.getoption("storage_backend") != "postgres":
        yield lambda _: None
        return
    import psycopg

    dsn = os.environ.get("NEOSIAN_TEST_POSTGRES_DSN", "")
    with psycopg.connect(dsn, autocommit=True) as connection:
        yield lambda stamp: passed(connection, stamp)


@pytest.fixture
def storage(
    endpoints: tuple[Server, Server],
    storage_profile: tuple[dict[str, object], bool],
    pytestconfig: pytest.Config,
    between: Callable[[str], None],
) -> Storage:
    capabilities, portable = storage_profile
    local = pytestconfig.getoption("storage_backend") != "http"
    return Storage(
        *endpoints, "contract-" + uuid4().hex, capabilities, portable, local, between
    )
