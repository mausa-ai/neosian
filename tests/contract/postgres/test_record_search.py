"""Record search version 1 on Postgres with record search extension 1
(DESIGN §40.55): the handshake, `partial` and its `coverage`,
`store/index_records` and `neosian records index`, the refusals of a store
without it, and the hits and literal scores of the record search contracts
before and after indexing."""

from __future__ import annotations

import json
import os
import secrets
import subprocess
from collections.abc import Iterator
from contextlib import contextmanager
from typing import Any

import psycopg
import pytest
from psycopg.conninfo import make_conninfo

from tests.contract.postgres.test_records_wire import Database, recording
from tests.contract.records.searching import (
    HIT_KEYS,
    SEARCH,
    WHOLE_STORE,
    forbidden,
    message,
    refusal,
)
from tests.contract.records.support import record, write
from tests.contract.records.test_search_door import tools
from tests.contract.records.test_search_hits import SESSION, corpus
from tests.contract.support import ADMIN, LIMITED, Binary, Server, passed, serve

pytestmark = pytest.mark.postgres
INDEX = "store/index_records"
WHOLE: dict[str, Any] = {"complete": True, "skipped": [], "since": None, "unindexed": 0}
IMAGE = "iVBORw0KGgo/+09AZaz" * 40_000
INCOMPLETE = (
    "incomplete Postgres record search extension: a table or its SELECT grant"
    " is missing"
)

Link = psycopg.Connection[tuple[object, ...]]


@contextmanager
def searching(
    database: Database, binary: Binary, **env: str
) -> Iterator[tuple[Server, Link, str]]:
    """A server started after the operator installed the search extension."""
    with recording(database, binary, **env) as (_, link, name):
        install(binary, link, name)
        dsn = os.environ["NEOSIAN_TEST_POSTGRES_DSN"]
        with serve(binary, postgres_dsn=dsn, schema=name, extra_env=env) as server:
            yield server, link, name


def install(binary: Binary, link: Link, name: str) -> None:
    ddl = binary.run("schema", "search-postgres", "--schema", name)
    assert ddl.returncode == 0, ddl.stderr
    link.execute(ddl.stdout)


def partial(server: Server, query: str, **more: Any) -> dict[str, Any]:
    """One partial search, every key in its order."""
    body: dict[str, Any] = server.post(SEARCH, query=query, partial=True, **more)
    keys = ["hits", "order", "coverage"] if "order" in more else ["hits", "coverage"]
    assert list(body) == keys
    assert list(body["coverage"]) == ["complete", "skipped", "since", "unindexed"]
    for found in body["hits"]:
        assert list(found)[: len(HIT_KEYS)] == HIT_KEYS
    return body


def index(binary: Binary, *args: str, **env: str) -> list[dict[str, Any]]:
    done = subprocess.run(
        [str(binary.executable), "records", "index", *args],
        env=binary.environment() | env,
        cwd=binary.directory,
        capture_output=True,
        text=True,
        encoding="utf-8",
        timeout=60,
        check=False,
    )
    assert done.returncode == 0, done.stderr
    return [json.loads(line) for line in done.stdout.splitlines()]


def test_the_contracts_hits_are_the_same_waiting_and_indexed(
    database: Database, binary: Binary
) -> None:
    with recording(database, binary) as (server, link, name):
        told = server.request("/v1/capabilities", method="GET").body
        assert list(told)[-1] == "turn_records"
        corpus(server, lambda stamp: passed(link, stamp))
        asked: list[dict[str, Any]] = [
            {"query": "deploy CACHE", "order": order, "conversations": ids}
            for order in ["newest", "relevance"]
            for ids in [[SESSION], [SESSION, "nobody"]]
        ]
        expected = [server.post(SEARCH, **body) for body in asked]
        assert all(answer["hits"] for answer in expected)
        # A store without it reads everything, and says so when asked: a
        # client may have read the handshake of a replica that has it.
        for body, whole in zip(asked, expected, strict=True):
            answer = server.post(SEARCH, **body, partial=True)
            assert (answer.pop("coverage"), answer) == (WHOLE, whole)
        assert refusal(server, INDEX, {}, 400, "agent_configuration_error")[
            "message"
        ].startswith("record search is not enabled on this store;")

        install(binary, link, name)
        dsn = os.environ["NEOSIAN_TEST_POSTGRES_DSN"]
        with serve(binary, postgres_dsn=dsn, schema=name) as fresh:
            told = fresh.request("/v1/capabilities", method="GET").body
            assert told["record_search"] == {"version": 1}
            assert list(told)[-2:] == ["turn_records", "record_search"]
            waiting = [fresh.post(SEARCH, **body) for body in asked]
            assert waiting == expected
            step = fresh.post(INDEX)
            assert list(step) == ["turns", "records", "bytes", "more"]
            # Turn 1 was stored whole by append_turn, which this does not index.
            assert (step["turns"], step["more"]) == (1, False)
            assert fresh.post(INDEX, bytes=1024) == {
                "turns": 0,
                "records": 0,
                "bytes": 0,
                "more": False,
            }
            assert [fresh.post(SEARCH, **body) for body in asked] == expected
            for body, whole in zip(asked, expected, strict=True):
                answer = fresh.post(SEARCH, **body, partial=True)
                assert answer.pop("coverage") == WHOLE
                assert answer == whole


def test_a_writer_stores_turns_before_and_after_it_is_granted_the_search(
    database: Database, binary: Binary
) -> None:
    """The documented rollout with a role that owns nothing: the servers keep
    writing while the operator installs, grants, indexes and restarts."""
    with recording(database, binary) as (_, link, name):
        role, secret = f"{name}_writer", secrets.token_hex(16)
        admin = os.environ["NEOSIAN_TEST_POSTGRES_DSN"]
        dsn = make_conninfo(admin, user=role, password=secret)
        link.execute(f"CREATE ROLE \"{role}\" LOGIN PASSWORD '{secret}'")
        try:
            link.execute(
                f'GRANT USAGE ON SCHEMA "{name}" TO "{role}";'
                f'GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA "{name}"'
                f' TO "{role}"'
            )
            one = [record(0, 0, "user", "prompt", "needle one")]
            with serve(binary, postgres_dsn=dsn, schema=name) as server:
                write(server, "a", "d1", one, seal=True)
                install(binary, link, name)
                write(server, "a", "d2", one, seal=True)
            # Started before the grants, a server says what is missing.
            with serve(binary, postgres_dsn=dsn, schema=name) as server:
                error = refusal(
                    server, SEARCH, {"query": "x"}, 400, "agent_configuration_error"
                )
                assert error["message"] == INCOMPLETE
            for grant in documented_grants(binary):
                link.execute(
                    grant.replace("neosian.", f'"{name}".').replace(
                        " servers", f' "{role}"'
                    )
                )
            with serve(binary, postgres_dsn=dsn, schema=name) as server:
                told = server.request("/v1/capabilities", method="GET").body
                assert told["record_search"] == {"version": 1}
                assert partial(server, "needle")["coverage"] == WHOLE
                write(server, "a", "d3", one, seal=True)
                step = server.post(INDEX)
                assert (step["turns"], step["more"]) == (3, False)
                found = partial(server, "needle", conversations=["a"])
                assert [hit["turn"] for hit in found["hits"]] == [3, 2, 1]
                server.post("conversation/redact_turns", conversation_id="a", turns=[2])
                found = partial(server, "needle", conversations=["a"])
                assert [hit["turn"] for hit in found["hits"]] == [3, 1]
        finally:
            link.execute(f'DROP OWNED BY "{role}"; DROP ROLE "{role}"')


def documented_grants(binary: Binary) -> list[str]:
    """The GRANT statements of `neosian docs stores` for record search."""
    text = binary.run("docs", "stores").stdout
    section = text[text.index("neosian records index --schema neosian") :]
    block = section[section.index("```sql") + 6 :]
    found = [line.strip() for line in block[: block.index("```")].split(";")]
    assert len([one for one in found if one.startswith("GRANT")]) == 3, found
    return [one for one in found if one]


def test_a_turn_with_images_is_found_at_once_and_its_bytes_are_not_words(
    database: Database, binary: Binary
) -> None:
    with searching(database, binary) as (server, link, name):
        half = len(IMAGE) // 65_000 + 1
        records = [record(0, 0, "user", "prompt", "what does this screenshot show")]
        for chunk in range(half):
            piece = IMAGE[chunk * 65_000 : (chunk + 1) * 65_000]
            records.append(
                record(
                    chunk + 1,
                    1,
                    "tool",
                    "tool_result",
                    piece,
                    content="text" if chunk == 0 else None,
                    call_id="c",
                    chunk=chunk,
                    size=len(IMAGE),
                )
            )
        write(server, "a", "d", records, seal=True)
        held = f'SELECT count(*) FROM "{name}".record_search'
        assert link.execute(held).fetchone() == (0,), "storing indexes nothing"
        for _ in range(2):
            found = partial(server, "screenshot", conversations=["a"])
            assert ([hit["seq"] for hit in found["hits"]], found["coverage"]) == (
                [0],
                WHOLE,
            )
            lost = partial(server, IMAGE[70_000:70_060], conversations=["a"])
            assert lost == {"hits": [], "coverage": WHOLE}
            server.post(INDEX)
        assert link.execute(held).fetchone() == (1,)
        read = server.post(
            "conversation/read_records", conversation_id="a", turn=1, seq=1, piece=True
        )
        assert "".join(one["text"] for one in read["records"]) == IMAGE
        # Erasing the turn takes its search text in the same statement.
        server.post("conversation/redact_turns", conversation_id="a", turns=[1])
        assert link.execute(held).fetchone() == (0,)
        assert partial(server, "screenshot", conversations=["a"])["hits"] == []


def test_the_indexer_is_the_operators_and_its_command_resumes(
    database: Database, binary: Binary
) -> None:
    dsn = os.environ["NEOSIAN_TEST_POSTGRES_DSN"]
    with searching(database, binary) as (
        server,
        link,
        name,
    ):
        assert forbidden(server, INDEX, {}, LIMITED) == WHOLE_STORE
        for wrong in [{"bytes": 1023}, {"bytes": 67_108_865}]:
            assert message(server, INDEX, wrong) == (
                "bytes must be between 1024 and 67108864"
            )
        invalid: list[dict[str, Any]] = [{"bytes": "9"}, {"limit": 1}, {"bytes": None}]
        for body in invalid:
            message(server, INDEX, body)
        for number in range(6):
            one = record(0, 0, "user", "prompt", f"needle {number} " + "word " * 300)
            write(server, f"c-{number}", "x", [one], seal=True)
        step = server.post(INDEX, bytes=2048)
        assert (step["turns"], step["more"]) == (2, True)
        remote = index(binary, "--url", server.url, NEOSIAN_CLIENT_TOKEN=ADMIN)
        assert [(one["turns"], one["more"]) for one in remote] == [(4, False)]
        local = index(binary, "--schema", name, NEOSIAN_POSTGRES_DSN=dsn)
        assert local == [{"turns": 0, "records": 0, "bytes": 0, "more": False}]
        assert len(partial(server, "needle", limit=100)["hits"]) == 6


def test_an_agent_is_told_what_a_search_left_out(
    database: Database, binary: Binary
) -> None:
    """Turns the server says it has not indexed: more than one search reads
    directly, stated by their mapping so that the test stores no 20 MiB."""
    with searching(database, binary) as (server, link, name):
        for number in range(3):
            one = record(0, 0, "user", "prompt", f"needle {number}")
            write(server, "c", f"d{number}", [one], seal=True)
        link.execute(
            f'UPDATE "{name}".record_turns SET bytes = 20000000 WHERE turn < 3'
        )
        answer = partial(server, "needle", conversations=["c"], order="relevance")
        assert [hit["turn"] for hit in answer["hits"]] == [3]
        assert answer["coverage"] == WHOLE | {"complete": False, "unindexed": 2}
        env = {"NEOSIAN_CLIENT_TOKEN": server.token}
        flags = ["--url", server.url]
        [told] = tools(binary, flags, [{"query": "needle"}], env)
        said = told["content"][0]["text"]
        assert said.startswith(
            "[2 turns are still being indexed and were not searched."
            " Ask again in a minute.]\n"
        ), said
        server.post(INDEX)
        [told] = tools(binary, flags, [{"query": "needle"}], env)
        assert "indexed" not in told["content"][0]["text"]


@pytest.mark.parametrize(
    ("damage", "why"),
    [
        ("DROP TABLE {}.record_search_blocks", INCOMPLETE),
        ("DROP TABLE {}.record_search", INCOMPLETE),
        (
            "UPDATE {}.neosian_record_search SET version = 2",
            "unsupported Postgres record search extension",
        ),
    ],
)
def test_a_damaged_or_later_extension_is_refused_by_name(
    database: Database, binary: Binary, damage: str, why: str
) -> None:
    with searching(database, binary) as (_, link, name):
        link.execute(damage.format(f'"{name}"'))
        dsn = os.environ["NEOSIAN_TEST_POSTGRES_DSN"]
        with serve(binary, postgres_dsn=dsn, schema=name) as server:
            error = refusal(
                server, SEARCH, {"query": "x"}, 400, "agent_configuration_error"
            )
            assert error["message"] == why
