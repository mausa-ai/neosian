"""Say what failed in a GitHub run, on the page people open first: its summary.

The last job of a workflow runs this when another job failed; `python3
scripts/failed_checks.py RUN_ID` answers the same for any run.
"""

import argparse
import itertools
import json
import os
import re
import subprocess
import sys
import time
import urllib.error
import urllib.request
from collections.abc import Iterator
from pathlib import Path
from typing import Any

REPOSITORY = os.getenv("GITHUB_REPOSITORY", "mausa-ai/neosian")
STAMP = re.compile(r"^\ufeff?\d{4}-\d\d-\d\dT[\d:.]+Z ?")
COLOUR = re.compile(r"\x1b\[[0-9;]*m")
DOCKER = re.compile(r"^#\d+ \d+\.\d+ ")
END = "##[error]"
ORDINARY = END + "Process completed with exit code"
# What names a cause, best first. The first kind that a step printed is shown.
CAUSES = (
    # pytest's summary, the memory gate, the update check and cargo's list of tests.
    re.compile(r"^(FAILED |ERROR )|^test .* \.\.\. FAILED$"),
    re.compile(r"^error(\[\w+\])?: (?!could not compile|aborting due)"),
    re.compile(r"\b\w*(Error|Exception): |^Error: |panicked at "),
)
RUST_TEST = re.compile(r"^test (.+) \.\.\. FAILED$")
AFTER = re.compile(r"note: |stack backtrace:|thread '|---- |failures:|test |#")
FAILED = ("failure", "timed_out", "startup_failure", "cancelled")
SHOWN = 5
WIDTH = 600


class Stay(urllib.request.HTTPRedirectHandler):
    """A log is kept elsewhere, at an address that takes no token of ours."""

    def redirect_request(self, *_: Any) -> None:
        return None


def token() -> str:
    if given := os.getenv("GH_TOKEN"):
        return given
    command = ["gh", "auth", "token"]
    return subprocess.run(command, capture_output=True, text=True).stdout.strip()


def api(path: str) -> str:
    url = f"https://api.github.com/repos/{REPOSITORY}/{path}"
    headers = {"User-Agent": "neosian-failed-checks/1"}
    if known := token():
        headers["Authorization"] = f"Bearer {known}"
    request = urllib.request.Request(url, headers=headers)
    for attempt in range(1, 4):
        try:
            try:
                answer = urllib.request.build_opener(Stay).open(request, timeout=30)
            except urllib.error.HTTPError as error:
                if error.code not in (301, 302, 307, 308):
                    raise
                answer = urllib.request.urlopen(error.headers["Location"], timeout=30)
            with answer:
                body: bytes = answer.read()
            return body.decode("utf-8", "replace")
        except OSError:
            if attempt == 3:
                raise
            time.sleep(2 * attempt)
    raise AssertionError("unreachable")


def failing_lines(log: str) -> list[str]:
    """The lines of a job's log that say why it failed."""
    lines = [STAMP.sub("", line) for line in log.splitlines()]
    lines = [DOCKER.sub("", COLOUR.sub("", line)).rstrip() for line in lines]
    ends = [n for n, line in enumerate(lines) if line.startswith(END)]
    # A step that fails ends in one such line. What follows only cleans up.
    end = ends[0] if ends else len(lines)
    heads = [n for n, line in enumerate(lines[:end]) if line.startswith("##[group]Run")]
    begin = heads[-1] if heads else 0
    # The step's own command and settings come first, up to the group's end.
    while heads and begin < end and lines[begin] != "##[endgroup]":
        begin += 1
    step = [line for line in lines[begin:end] if line.strip()]
    kinds = (causes(step, cause) for cause in CAUSES)
    found = next((lines for lines in kinds if lines), None)
    if found is None:
        found = [line for line in step if not line.startswith("##[")][-SHOWN:]
    if ends and not lines[end].startswith(ORDINARY):
        found = [lines[end].removeprefix(END), *found]
    more = [f"and {len(found) - SHOWN} more"] if len(found) > SHOWN else []
    return [*(line[:WIDTH] for line in found[:SHOWN]), *more]


def causes(step: list[str], cause: re.Pattern[str]) -> list[str]:
    """Matching lines once each. A Rust test's own line only names it, so the reason
    it gave stands there instead."""
    found: list[str] = []
    for number, line in enumerate(step):
        if not cause.search(line):
            continue
        at = number
        if test := RUST_TEST.match(line):
            start = f"thread '{test[1]}' "
            told = (n for n, text in enumerate(step) if text.startswith(start))
            at = next(told, number)
        text = reason(step, at) if "panicked at " in step[at] else line.strip()
        found += [text] if text not in found else []
    return found


def reason(step: list[str], number: int) -> str:
    """A panic says where on its first line and why on the next ones."""
    why = itertools.takewhile(lambda line: not AFTER.match(line), step[number + 1 :])
    return " ".join(line.strip() for line in [step[number], *itertools.islice(why, 4)])


def failures(jobs: list[dict[str, Any]]) -> Iterator[str]:
    # Cancelled ones last: another failure may have stopped them.
    for job in sorted(jobs, key=lambda job: job["conclusion"] == "cancelled"):
        if job["conclusion"] not in FAILED:
            continue
        step = next((s for s in job["steps"] if s["conclusion"] == "failure"), None)
        yield f"### [{job['name']}]({job['html_url']})\n"
        if not job["steps"]:
            yield "GitHub gave this job no machine; run it again.\n"
            continue
        if step:
            yield f"Step: `{step['name']}`\n"
        try:
            lines = failing_lines(api(f"actions/jobs/{job['id']}/logs"))
        except OSError as error:
            lines = [f"its log could not be read: {error}"]
        yield "\n".join(["~~~~text", *lines, "~~~~\n"])


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", nargs="?", default=os.getenv("GITHUB_RUN_ID"))
    run = parser.parse_args().run
    if not run:
        parser.error("which run?")
    jobs = json.loads(api(f"actions/runs/{run}/jobs?per_page=100"))["jobs"]
    report = "\n".join(["## What failed\n", *failures(jobs)])
    sys.stdout.reconfigure(encoding="utf-8")  # type: ignore[union-attr]
    print(report)
    if summary := os.getenv("GITHUB_STEP_SUMMARY"):
        with Path(summary).open("a", encoding="utf-8") as page:
            page.write(report + "\n")


if __name__ == "__main__":
    main()
