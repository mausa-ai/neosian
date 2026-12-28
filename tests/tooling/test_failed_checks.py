"""The summary of a failed run names the cause from logs as GitHub gives them."""

from __future__ import annotations

from pathlib import Path

import pytest
import yaml

from scripts import failed_checks

ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS = ROOT / ".github/workflows"


def log(*lines: str) -> str:
    before = ["##[group]Run make install", "##[endgroup]", "error: an earlier step's"]
    step = [
        "##[group]Run make test",
        "make test",
        "shell: /usr/bin/bash",
        "##[endgroup]",
    ]
    after = ["Post job cleanup.", "error: of the cleanup"]
    end = ["##[error]Process completed with exit code 2."]
    text = [*before, *step, *lines, *end, *after]
    return "\n".join(f"2026-12-28T06:14:00.1234567Z {line}" for line in text)


@pytest.mark.parametrize(
    ("lines", "shown"),
    [
        (
            [
                "AssertionError: x",
                "\x1b[31mFAILED\x1b[0m tests/a.py::b - assert 1 == 2",
            ],
            ["FAILED tests/a.py::b - assert 1 == 2"],
        ),
        (
            ["error[E0432]: unresolved import `a::B`", "error: could not compile `n`"],
            ["error[E0432]: unresolved import `a::B`"],
        ),
        (
            ["#23 45.1 error[E0599]: no method", "ERROR: failed to build"],
            ["error[E0599]: no method"],
        ),
        (
            ["thread 'main' (1) panicked at a.rs:1:2:", "No provider", "note: x"],
            ["thread 'main' (1) panicked at a.rs:1:2: No provider"],
        ),
        (
            ["1", "2", "", "3", "4", "5", "the disk is full"],
            ["2", "3", "4", "5", "the disk is full"],
        ),
        (
            [
                "test a::b ... FAILED",
                "test c ... FAILED",
                "---- a::b stdout ----",
                "",
                "thread 'a::b' (15) panicked at a.rs:135:17:",
                "assertion `left == right` failed",
                '  left: "no"',
                ' right: "ready"',
                "note: run with `RUST_BACKTRACE=1`",
            ],
            [
                "thread 'a::b' (15) panicked at a.rs:135:17: assertion `left == right`"
                ' failed left: "no" right: "ready"',
                "test c ... FAILED",
            ],
        ),
        (
            [f"test t::{n} ... FAILED" for n in range(7)],
            [*(f"test t::{n} ... FAILED" for n in range(5)), "and 2 more"],
        ),
    ],
)
def test_the_lines_that_name_the_cause(lines: list[str], shown: list[str]) -> None:
    assert failed_checks.failing_lines(log(*lines)) == shown


def test_what_github_says_itself_comes_first() -> None:
    text = "\n".join(["working", "##[error]The operation was canceled."])
    assert failed_checks.failing_lines(text) == [
        "The operation was canceled.",
        "working",
    ]


def test_a_job_without_a_machine_and_one_whose_log_is_gone(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    def gone(_path: str) -> str:
        raise OSError("timed out")

    monkeypatch.setattr(failed_checks, "api", gone)
    step = {"name": "Run make test", "conclusion": "failure"}
    jobs = [
        {"name": name, "id": 1, "html_url": "u", "conclusion": end, "steps": steps}
        for name, end, steps in (
            ("stopped", "cancelled", []),
            ("waited", "failure", []),
            ("tested", "failure", [step]),
            ("fine", "success", [step]),
        )
    ]
    report = "\n".join(failed_checks.failures(jobs))
    assert "[waited](u)" in report and "no machine" in report
    assert "Step: `Run make test`" in report and "timed out" in report
    assert "fine" not in report
    assert report.index("[tested]") < report.index("[stopped]")


@pytest.mark.parametrize("name", ["ci", "publish-core", "verify-release"])
def test_the_summary_waits_for_every_job_of_its_workflow(name: str) -> None:
    jobs = yaml.safe_load((WORKFLOWS / f"{name}.yml").read_text())["jobs"]
    last = jobs.pop("what-failed")
    assert set(last["needs"]) == set(jobs)
    # A job without a machine counts as cancelled, and failure() does not see it.
    assert "'failure'" in last["if"] and "'cancelled'" in last["if"]
