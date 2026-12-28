"""Which releases the update check starts from, and where it runs."""

from __future__ import annotations

from pathlib import Path

import pytest
import yaml

from scripts import check_update

ROOT = Path(__file__).resolve().parents[2]


@pytest.mark.parametrize(
    ("version", "missing", "expected"),
    [
        ("3.7.1", {"3.2.0"}, ["3.7.0", "3.0.0"]),
        # A version in the changelog that was never published is passed over.
        ("3.3.0", {"3.2.0"}, ["3.1.0", "3.0.0"]),
        ("3.0.1", set(), ["3.0.0"]),
        # A new major has none before it: the last of the major before stands in.
        ("4.0.0", set(), ["3.7.1"]),
    ],
)
def test_the_previous_release_and_the_first_of_the_major(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
    version: str,
    missing: set[str],
    expected: list[str],
) -> None:
    names = ["4.0.0", "3.7.1", "3.7.0", "3.3.0", "3.2.0", "3.1.0", "3.0.1", "3.0.0"]
    (tmp_path / "docs").mkdir()
    text = "\n".join(f"## [{name}] - 2026-12-28" for name in [*names, "2.20.0"])
    (tmp_path / "docs/CHANGELOG.md").write_text(text)
    monkeypatch.setattr(check_update, "RELEASE", tmp_path)
    monkeypatch.setattr(check_update, "VERSION", version)
    monkeypatch.setattr(check_update, "published", lambda v: v not in missing)
    assert check_update.starts() == expected


def test_it_runs_on_three_systems_before_a_release_and_on_all_after_it() -> None:
    workflows = ROOT / ".github/workflows"
    ci = yaml.safe_load((workflows / "ci.yml").read_text())["jobs"]["rust"]["steps"]
    [step] = [s for s in ci if "check_update.py" in s.get("run", "")]
    for system in ("ubuntu-24.04", "macos-15", "windows-2025"):
        assert f"'{system}'" in step["if"]
    after = yaml.safe_load((workflows / "verify-release.yml").read_text())
    steps = after["jobs"]["archives"]["steps"]
    [step] = [s for s in steps if "check_update.py --published" in s.get("run", "")]
    assert "if" not in step
