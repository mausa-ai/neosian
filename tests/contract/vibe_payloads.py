"""Mistral Vibe 3.1.5's hook payloads and session store, captured live on
2026-11-29 in a temporary `VIBE_HOME` (two headless turns; the orchestrator's
`record/investigation-2026-11-28/streams/vibe-live-2026-11-29/`). The payloads
are literal with the temporary directories written as `$VIBE_HOME` and `$WORK`.
`fixtures/vibe-3.1.5-session/` holds the session directory's `CURRENT`, both
generations' `manifest.json` and `checkpoint.json` and the journal segments,
byte for byte (they hold no path and no user name). Derived, and named so
below: the `CURRENT` of generation 35 (the state between the two turns), the
journal cut before turn two's commit, and payload variants from the
documented wire shapes (a failed tool call, a second candidate, a subagent)."""

from __future__ import annotations

import hashlib
import json
import shutil
from pathlib import Path
from typing import Any

NATIVE = "8cd40dd0-09a4-4528-28ec-4165df6c12f5"
FIXTURE = Path(__file__).parent / "fixtures" / "vibe-3.1.5-session"
TURN_1 = "turn-e3b3bf8f8928a9303dded640fabc372d"
TURN_2 = "turn-2fe710aaa1a97b35b5e60578356ab64d"
PROMPT_1 = (
    "Read the file note.txt in this directory and reply with its first word. "
    "If you were given a startup canary word, repeat it as well."
)
PROMPT_2 = "What word did you read earlier? Reply with that single word."
ANSWER_1 = "First word of `note.txt`: **banana**\n\nStartup canary word: **zebra-7741**"
ANSWER_2 = "banana"
CALL = "bIM2ArLRP"
OUTPUT = (
    "content: banana split\nsecond line\n\nfile_size_bytes: 25\nlines_read: 2\n"
    "next_offset: None\noffset: 0\npath: $WORK/note.txt\nreturned_bytes: 25\n"
    "total_lines: 2\nwas_truncated: False"
)

_COMMON: dict[str, Any] = {
    "session_id": NATIVE,
    "transcript_path": f"$VIBE_HOME/logs/session/unified/{NATIVE}",
    "cwd": "$WORK",
    "parent_session_id": None,
}
CAPTURED: dict[str, list[dict[str, Any]]] = {
    "session_start": [
        {"source": "startup", "agent_name": "default", "model": "mistral-large-4-0"},
        {"source": "resume", "agent_name": "default", "model": "mistral-large-4-0"},
    ],
    "pre_agent": [
        {"agent_name": "default", "turn_id": TURN_1, "prompt": PROMPT_1},
        {"agent_name": "default", "turn_id": TURN_2, "prompt": PROMPT_2},
    ],
    "post_tool": [
        {
            "tool_name": "file_system.read_file",
            "tool_call_id": CALL,
            "tool_input": {"file_path": "$WORK/note.txt"},
            "tool_status": "success",
            "tool_output": {
                "content": "banana split\nsecond line\n",
                "file_size_bytes": 25,
                "lines_read": 2,
                "next_offset": None,
                "offset": 0,
                "path": "$WORK/note.txt",
                "returned_bytes": 25,
                "total_lines": 2,
                "was_truncated": False,
            },
            "tool_output_text": OUTPUT,
            "tool_error": None,
            "duration_ms": 12,
        }
    ],
    "post_agent": [
        {"agent_name": "default", "turn_id": TURN_1, "response_text": ANSWER_1},
        {"agent_name": "default", "turn_id": TURN_2, "response_text": ANSWER_2},
    ],
    "notification": [
        {
            "notification_type": "turn_completed",
            "message": "Vibe finished its turn",
            "agent_name": "default",
        }
    ]
    * 2,
    "session_end": [{"reason": "exit"}] * 2,
}


def payload(
    event: str, vibe_home: Path, work: Path, index: int = 0, **changes: Any
) -> str:
    """One captured callback as Vibe writes it to the hook's stdin."""
    body = {"hook_event_name": event, **_COMMON, **CAPTURED[event][index], **changes}
    text = json.dumps(body)
    return text.replace("$VIBE_HOME", str(vibe_home)).replace("$WORK", str(work))


def session(vibe_home: Path, state: str, native: str = NATIVE) -> Path:
    """The session directory as it stood at `state`:

    - `after-turn-2`: as captured (generation 55 current, both journals);
    - `after-turn-1` (derived `CURRENT`): generation 35 current, no journal;
    - `during-turn-2` (derived `CURRENT`): generation 35 current with the
      captured journal of turn two, which commits it;
    - `uncommitted` (derived): the same, cut before turn two's commit."""
    directory = vibe_home / "logs" / "session" / "unified" / native
    shutil.copytree(FIXTURE, directory)
    current = json.loads((FIXTURE / "CURRENT").read_text())
    current["session_id"] = native
    if state != "after-turn-2":
        manifest = directory / "generations/0000000000000035/manifest.json"
        current.update(
            generation="0000000000000035",
            snapshot_sequence=35,
            manifest_sha256=hashlib.sha256(manifest.read_bytes()).hexdigest(),
        )
        shutil.rmtree(directory / "generations/0000000000000055")
        (directory / "journal/0000000000000056.jsonl").unlink()
    if state == "after-turn-1":
        (directory / "journal/0000000000000036.jsonl").unlink()
    if state == "uncommitted":
        journal = directory / "journal/0000000000000036.jsonl"
        kept = [
            line
            for line in journal.read_text().splitlines(keepends=True)
            if json.loads(line)["sequence"] < 54
        ]
        journal.write_text("".join(kept))
    (directory / "CURRENT").write_text(json.dumps(current, separators=(",", ":")))
    return directory
