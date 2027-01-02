"""With full encryption the host knows projects by numbers, and every computer of the
person by their names."""

from __future__ import annotations

import hashlib
import json
import subprocess
import tomllib
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

from tests.contract.chat_support import login
from tests.contract.profile_support import run
from tests.contract.sealed_support import SealedHost, sealed_host, turned_off
from tests.contract.support import Binary
from tests.contract.test_machine_login import TRUST

pytestmark = pytest.mark.contract


@pytest.fixture
def host() -> Iterator[SealedHost]:
    with sealed_host() as found:
        found.create = True
        yield found


def computer(binary: Binary, home: Path) -> Binary:
    home.mkdir(exist_ok=True)
    return Binary(binary.executable, home)


def checkout(home: Path, name: str, remote: str) -> Path:
    """The same repository can have another folder name on another computer."""
    folder = home / name
    folder.mkdir()
    address = f"https://git.example.test/ada/{remote}.git"
    git = ["git", "-C", str(folder)]
    subprocess.run([*git, "init", "--quiet"], check=True)
    subprocess.run([*git, "remote", "add", "origin", address], check=True)
    return folder


def folder(home: Path, name: str) -> Path:
    """One without a repository, which nobody can recognise."""
    made = home / name
    made.mkdir()
    return made


def joined(binary: Binary, host: SealedHost, folder: Path, *args: str) -> Any:
    where = ("--project", str(folder), *args)
    return login(binary, host, host.allow, project=where)[-1]


def refreshed(binary: Binary, *args: str) -> Any:
    done = run(binary, "login", "--refresh", "--json", *args, env=TRUST)
    assert done.returncode == 0, (done.stdout, done.stderr)
    return json.loads(done.stdout)


def memory(binary: Binary, folder: Path, *args: str) -> str:
    """As a command does it in this folder."""
    done = subprocess.run(
        [str(binary.executable), "memory", *args],
        cwd=folder,
        env={**binary.environment(), **TRUST},
        capture_output=True,
        text=True,
        timeout=30,
        check=False,
    )
    assert done.returncode == 0, (done.stdout, done.stderr)
    return done.stdout


def profile_of(binary: Binary, name: str) -> Any:
    return tomllib.loads((binary.home / "profiles" / f"{name}.toml").read_text())


def test_a_project_has_its_name_on_every_computer_and_none_at_the_host(
    binary: Binary, tmp_path: Path, host: SealedHost
) -> None:
    desk, lap = (computer(binary, tmp_path / name) for name in ("desk", "lap"))
    shop = checkout(desk.directory, "giraffe-shop", "giraffe")
    # A computer that signs in for the first time has no keys when it asks the host.
    done = joined(desk, host, shop, "--workspace", "new")
    assert done["project"]["profile"] == "giraffe-shop", done
    assert done["managed"] == ["giraffe-shop", "personal"]
    memory(desk, shop, "create", "/project/plan", "--content", "Sell okapis.")

    # Another computer finds the project by its repository, whatever the folder is called.
    here = checkout(lap.directory, "zebra", "giraffe")
    done = joined(lap, host, here)
    assert done["project"]["profile"] == "giraffe-shop", done
    assert "Sell okapis." in memory(lap, here, "view", "/project/plan")

    # A second project, made later, reaches the first computer with the next look.
    farm = checkout(lap.directory, "walrus farm", "walrus")
    made = refreshed(lap, "--workspace", "new", "--project", str(farm))
    assert made["project"]["profile"] == "walrus-farm"
    memory(lap, farm, "create", "/project/plan", "--content", "Feed them.")
    assert refreshed(desk)["managed"] == ["giraffe-shop", "personal", "walrus-farm"]
    # Each one reads the other under its name.
    assert "Feed them." in memory(desk, shop, "view", "/walrus-farm/plan")

    sent = [data for path, _, _, data in host.calls if path == "/workspaces"]
    plain = hashlib.sha256(b"git.example.test/ada/giraffe").hexdigest()
    assert [one["name"] for one in sent] == ["Project", "Project"]
    assert plain not in json.dumps(sent) and sent[0]["repository_key"][:7] == "sha256:"
    assert not host.holds("giraffe", "zebra", "walrus", "okapis")
    # For the day on which the host may know it again.
    known = [one["repository"] for one in host.index() if one["do"] == "project"]
    assert known[0] == f"sha256:{plain}" and len(set(known)) == 2


def test_projects_keep_their_folders_when_the_host_knows_them_again(
    binary: Binary, tmp_path: Path, host: SealedHost
) -> None:
    desk = computer(binary, tmp_path / "desk")
    shop, farm = (folder(desk.directory, name) for name in ("giraffe-shop", "farm"))
    for one in (shop, farm):
        joined(desk, host, one, "--workspace", "new")
    memory(desk, shop, "create", "/project/plan", "--content", "Sell okapis.")
    with turned_off(host, binary, tmp_path / "host"):
        # The host has names of its own again.
        done = refreshed(desk)
        managed = ["farm", "giraffe-shop", "personal"]
        assert done["managed"] == managed and not done["removed"]
        memory(desk, shop, "create", "/project/plan", "--content", "Sell zebras.")
        assert "Sell zebras." in memory(desk, farm, "view", "/giraffe-shop/plan")
        assert refreshed(desk)["managed"] == managed


@pytest.mark.parametrize("is_other_order", [False, True])
def test_two_projects_of_one_name_stay_apart_when_the_host_knows_them_again(
    binary: Binary, tmp_path: Path, host: SealedHost, is_other_order: bool
) -> None:
    """Each computer numbers them as it met them. The host has one order only."""
    desk, lap = (computer(binary, tmp_path / name) for name in ("desk", "lap"))
    joined(lap, host, folder(lap.directory, "elsewhere"), "--workspace", "none")
    joined(desk, host, folder(desk.directory, "shop"), "--workspace", "new")
    shop = folder(lap.directory, "shop")
    made = refreshed(lap, "--workspace", "new", "--project", str(shop))
    here = made["project"]["profile"]
    workspace = profile_of(lap, here)["workspace_id"]
    if is_other_order:
        one, two = host.made.values()
        host.made = {"project": two, "project-2": one}
    names = sorted(made["managed"])
    with turned_off(host, binary, tmp_path / "host"):
        done = refreshed(lap)
        assert sorted(done["managed"]) == names and not done["removed"]
        assert profile_of(lap, here)["workspace_id"] == workspace
        memory(lap, shop, "create", "/project/plan", "--content", "Of the lap.")
        assert host.store is not None
        scope = f"workspace:{workspace}"
        kept = host.store.post("memory/list_documents", scope=scope)
        assert [one["path"] for one in kept["entries"]] == ["plan"]


def test_a_repeated_login_makes_a_project_once(
    binary: Binary, tmp_path: Path, host: SealedHost
) -> None:
    desk = computer(binary, tmp_path / "desk")
    joined(desk, host, folder(desk.directory, "one"), "--workspace", "new")
    done = joined(desk, host, folder(desk.directory, "two"), "--workspace", "new")
    assert done["project"]["profile"] == "two"
    assert done["managed"] == ["one", "personal", "two"]
    assert list(host.made) == ["project", "project-2"]


def test_a_computer_that_may_not_read_yet_says_so_and_goes_on_later(
    binary: Binary, tmp_path: Path, host: SealedHost
) -> None:
    desk, lap = (computer(binary, tmp_path / name) for name in ("desk", "lap"))
    shop = checkout(desk.directory, "giraffe", "giraffe")
    joined(desk, host, shop, "--workspace", "new")
    here = checkout(lap.directory, "giraffe", "giraffe")
    lines = login(lap, host, project=("--project", str(here)))
    assert lines[-1]["managed"] == ["personal"] and not lines[-1]["project"]
    # The person allows it afterwards, and the next session of an agent sees that.
    host.allow(lines[0]["verification_uri_complete"])
    assert run(lap, "chat", "status", env=TRUST).returncode == 0
    began = {"session_id": "native-1", "cwd": str(here), "source": "startup"}
    began["hook_event_name"] = "SessionStart"
    command = ("record", "--agent", "claude-code")
    done = run(lap, *command, env=TRUST, stdin=json.dumps(began))
    assert done.returncode == 0, done.stderr
    assert (lap.home / "profiles/giraffe.toml").exists()
