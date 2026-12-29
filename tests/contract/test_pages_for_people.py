"""What the command line tells a person: short, whole words, and the way to the rest."""

import json
import os
import re

import pytest

from tests.contract.profile_support import PROFILE, bind, install
from tests.contract.support import Binary
from tests.contract.test_login_output import terminal, unix
from tests.contract.test_messages_page import STORE, messages, send

SCOPE = ("--scope", "user:demo")
EVERYDAY = [
    "login",
    "setup",
    "status",
    "doctor",
    "update",
    "remote",
    "logout",
    "memory",
    "search",
    "recall",
    "messages",
    "chat",
    "questions",
    "board",
    "docs",
]


def test_help_starts_with_the_commands_of_every_day(binary: Binary) -> None:
    short = binary.run().stdout
    assert binary.run("--help").stdout == binary.run("help").stdout == short
    named = re.findall(r"^  ([a-z]+) {2,}\S", short, re.M)
    assert named == EVERYDAY
    # The texts stand under each other, however long a name is.
    columns = re.findall(r"^  [a-z]+ {2,}(?=\S)", short, re.M)
    assert len({len(column) for column in columns}) == 1
    whole = binary.run("help", "--all").stdout
    listed = set(re.findall(r"^  ([a-z-]+) {2,}\S", whole, re.M)) - {"help"}
    assert set(EVERYDAY) < listed
    counted = re.search(r"^(\d+) more, .*neosian help --all$", short, re.M)
    assert counted and int(counted[1]) == len(listed) - len(EVERYDAY)
    one = binary.run("help", "memory", "search").stdout
    assert one == binary.run("memory", "search", "--help").stdout and "QUERY" in one


def test_a_search_shows_the_words_and_the_command_to_read_on(binary: Binary) -> None:
    text = "# Ports\n\n" + "filler " * 100 + "\n\nThe proxy listens on Port 5433.\n"
    create = ("memory", "create", "/memories/network", *SCOPE)
    assert binary.run(*create, "--content", text).returncode == 0
    found = binary.run("memory", "search", "PORT proxy", *SCOPE).stdout
    assert found.startswith("1 document about \u201cPORT proxy\u201d, best first\n\n")
    assert re.search(r"^/memories/network  changed today \d\d:\d\d$", found, re.M)
    assert "The proxy listens on Port 5433." in found
    assert found.endswith("\nRead one: neosian memory view /memories/network\n")
    for hidden in ("score", "scope=", "actor", "\x1b"):
        assert hidden not in found
    none = binary.run("memory", "search", "zebra", *SCOPE).stdout
    assert none.startswith("Nothing was found about \u201czebra\u201d\n")


def test_a_document_comes_back_byte_for_byte(binary: Binary) -> None:
    for name, text in (("plain", "one\n\ttwo\x1b[31m \n\n"), ("open", "no last line")):
        path = f"/memories/{name}"
        made = binary.run("memory", "create", path, "--content", text, *SCOPE)
        assert made.returncode == 0, made.stderr
        raw = binary.run("memory", "view", "--raw", path, *SCOPE)
        assert (raw.returncode, raw.stdout, raw.stderr) == (0, text, "")
    missing = binary.run("memory", "view", "--raw", "/memories/none", *SCOPE)
    assert missing.returncode == 1 and missing.stdout == ""
    assert "memory_document_not_found" in missing.stderr
    both = binary.run("memory", "view", "--raw", "/memories/open", "--json", *SCOPE)
    assert both.returncode == 2


def test_a_profile_reads_as_text_and_json_has_all(binary: Binary) -> None:
    install(binary, PROFILE)
    bind(binary, "--root", str(binary.directory / "knowledge"))
    text = binary.run("profile", "show", "portable").stdout
    assert text.startswith("portable\n") and "/project" in text and "{" not in text
    assert "neosian profile show --json" in text
    assert binary.json("profile", "show", "portable")["profile"] == "portable"
    wrong = binary.run("profile", "show", "absent")
    assert wrong.returncode == 2 and wrong.stdout == ""


def test_a_message_is_found_by_its_words(binary: Binary) -> None:
    long = send(binary, "word " * 200 + "The Invoice is paid")
    send(binary, "another")
    listed = messages(binary, "list", "--match", "invoice").stdout
    assert f"{long['id'][:8]}.1" in listed and "another" not in listed
    answer = json.loads(messages(binary, "list", "--match", "INVOICE", "--json").stdout)
    assert [item["id"] for item in answer["data"]["items"]] == [long["id"]]
    assert answer["data"]["total"] == 1
    none = messages(binary, "list", "--match", "zebra").stdout
    assert none.startswith("No message has \u201czebra\u201d in it.\n")
    assert messages(binary, "view", "--match", "x").returncode == 2


@unix
def test_a_person_finishes_a_message_by_its_name_and_an_agent_says_who(
    binary: Binary,
) -> None:
    due = ("--due-at", "2026-01-02T09:00:00Z", "--for", "user")
    sent = send(binary, "Pay the rent", *due)
    argv = ["messages", "complete", f"{sent['id'][:8]}.1", "--outcome", "paid"]
    argv += ["--root", str(binary.home), *STORE]
    code, shown = terminal(binary, argv, {"CLAUDECODE": "1"}, [])
    assert code == 1 and "an explicit calling session is required" in shown
    # In a pipe nobody types, so nobody is assumed.
    assert binary.run(*argv).returncode == 1
    code, shown = terminal(binary, argv, {}, [])
    assert code == 0 and f"Reminder {sent['id'][:8]}.1 is done" in shown, shown
    assert "Pay the rent" not in messages(binary, "list").stdout


@unix
def test_a_person_sees_and_finishes_what_is_for_one_session(binary: Binary) -> None:
    sent = send(binary, "Only for you", "--conversation", "w-one")
    name = f"{sent['id'][:8]}.1"
    store = ["--root", str(binary.home), *STORE]
    listed = ["messages", "list", *store]
    agent = {"CLAUDECODE": "1"}
    assert "Only for you" not in terminal(binary, listed, agent, [])[1]
    assert "Only for you" in terminal(binary, listed, {}, [])[1]
    # Who asks is no argument: a session cannot take the person's place by its name.
    withdraw = ["messages", "cancel", name, *store]
    code, shown = terminal(binary, [*withdraw, "--session", "person"], agent, [])
    assert code == 1 and "not a recipient" in shown
    code, shown = terminal(binary, withdraw, {}, [])
    assert code == 0 and f"{name} is cancelled" in shown, shown
    by_hand = ["messages", "send", "--body", "x", "--json", *store]
    assert '"source":null' in terminal(binary, by_hand, {}, [])[1]


def test_the_page_of_the_reminders_needs_neosian_cloud(binary: Binary) -> None:
    none = binary.run("messages", "open")
    assert none.returncode == 1 and "not signed in" in none.stderr


@unix
@pytest.mark.parametrize(
    "extra", [{"NO_COLOR": "1"}, {"NEOSIAN_PLAIN": "1"}, {"CODEX_CI": "1"}, {}]
)
def test_colours_are_for_people(binary: Binary, extra: dict[str, str]) -> None:
    master = terminal_bytes(binary, ["status"], extra)
    assert (b"\x1b[" in master) == (not extra)


def terminal_bytes(binary: Binary, argv: list[str], extra: dict[str, str]) -> bytes:
    import pty
    import subprocess

    primary, secondary = pty.openpty()
    env = {k: v for k, v in binary.environment().items() if k != "NO_COLOR"} | extra
    process = subprocess.Popen(
        [str(binary.executable), *argv],
        stdin=secondary, stdout=secondary, stderr=secondary,
        cwd=binary.directory, env=env,
    )  # fmt: skip
    os.close(secondary)
    seen = b""
    while True:
        try:
            chunk = os.read(primary, 4096)
        except OSError:
            break
        if not chunk:
            break
        seen += chunk
    os.close(primary)
    assert process.wait(30) == 0, seen
    return seen
