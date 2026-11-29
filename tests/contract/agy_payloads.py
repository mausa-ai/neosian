"""Antigravity CLI 1.5.15's hook payloads and transcript, as captured live on
2026-11-28 (`record/investigation-2026-11-28/streams/agy-hook-payloads/`,
`agy-transcript_full.excerpt.jsonl`) and scrubbed: the home is `$HOME`, the
working directory `$WORK`. The transcript's user step is the captured one
with its trimmed tail completed in the same wrapper; nothing here is
derived from documentation alone."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

NATIVE = "368faa30-7727-4639-bd54-8d3342848ba8"
PROMPT = (
    "Read the file note.txt in this directory and reply with its first word, "
    "then the magic word from your context."
)
BRAIN = f".gemini/antigravity-cli/brain/{NATIVE}"
TRANSCRIPT = f"{BRAIN}/.system_generated/logs/transcript_full.jsonl"
CALL = "call_11068107331699622103"
OUTPUT = "Showing lines 1-2 of 2\n1: banana split\n2: second line"
ANSWER = "banana ZANZIBAR"

_COMMON: dict[str, Any] = {
    "artifactDirectoryPath": f"~/{BRAIN}",
    "conversationId": NATIVE,
    "cwd": "$WORK",
    "lastUserInput": PROMPT,
    "modelName": "gemini-3.8-flash-low",
    "transcriptPath": f"~/{TRANSCRIPT}",
    "workspacePaths": ["$WORK"],
}
_TOOL: dict[str, Any] = {
    "stepIdx": 3,
    "toolCall": {"args": {"Path": "$WORK/note.txt"}, "id": CALL, "name": "read_file"},
}
# The callbacks of one turn with one tool round, in the order agy fired them.
CAPTURED: dict[str, list[dict[str, Any]]] = {
    "SessionStart": [{}],
    "PreInvocation": [
        {"initialNumSteps": 1, "invocationNum": 0},
        {"initialNumSteps": 4, "invocationNum": 1},
    ],
    "PreToolUse": [_TOOL],
    "PostToolUse": [{**_TOOL, "error": ""}],
    "PostInvocation": [
        {"initialNumSteps": 1, "invocationNum": 0},
        {"initialNumSteps": 4, "invocationNum": 1},
    ],
    "Stop": [
        {
            "continuationActive": False,
            "error": "",
            "executionNum": 0,
            "fullyIdle": True,
            "terminationReason": "NO_TOOL_CALL",
        }
    ],
}


def payload(event: str, work: Path, index: int = 0, **changes: Any) -> str:
    """One captured callback as agy writes it to the hook's stdin."""
    body = {**_COMMON, **CAPTURED[event][index], "hookEventName": event, **changes}
    return json.dumps(body).replace("$WORK", str(work))


def wrapped(prompt: str) -> str:
    return (
        f"<USER_REQUEST>\n{prompt}\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\n"
        "The current local time is: 2026-11-28T22:14:15+01:00.\n</ADDITIONAL_METADATA>"
    )


def step(index: int, source: str, kind: str, **body: Any) -> dict[str, Any]:
    return {
        "step_index": index,
        "source": source,
        "type": kind,
        "status": "DONE",
        "created_at": "2026-11-28T21:14:15Z",
        **body,
    }


def turn(
    first: int, prompt: str, output: str, answer: str, system: bool = True
) -> list[dict[str, Any]]:
    """One turn as the captured transcript holds it, from step `first`."""
    steps = [step(first, "USER_EXPLICIT", "USER_INPUT", content=wrapped(prompt))]
    if system:
        steps.append(
            step(first + 1, "SYSTEM_SDK", "SYSTEM_MESSAGE", content="injected start")
        )
    at = first + len(steps)
    call = {"name": "read_file", "args": {"Path": "$WORK/note.txt"}}
    return [
        *steps,
        step(at, "MODEL", "PLANNER_RESPONSE", tool_calls=[call]),
        step(at + 1, "MODEL", "GENERIC", content=output),
        step(at + 2, "MODEL", "PLANNER_RESPONSE", content=answer),
    ]


def write(home: Path, steps: list[dict[str, Any]], prefix: str = "") -> Path:
    """The session's transcript under `home`, after `prefix` bytes."""
    path = home / TRANSCRIPT
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(prefix + "".join(json.dumps(s) + "\n" for s in steps))
    return path
