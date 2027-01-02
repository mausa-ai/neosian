"""The reviewed, intentional differences from the frozen expectations.

`expected.json` is the released behavior and never changes. `deltas.json`
lists each answer a ledger decision changed on purpose: the case, the path
of the value inside its expected output, the new literal, and the decision.
#448: `recall_turn` gained `view`, `seq` and `part`, its
default answer became the light view, and its description and schema name
the new inputs; `continue_session` gained `view`, whose default is its
released answer, so only its description and schema are listed;
`search_history` gained `kinds` and record hits, whose answers on the plain
store this corpus records to are the released ones, so only its description
and schema are listed. #471: Muse Code refuses hook output that starts with
`[`, so the released session-start text is given in Muse's JSON answer, word
for word. #472: `messages` asks for a body that makes sense alone, and says
who is told of a due reminder. #473: it also says whom a reminder is for and how
it repeats, with five new fields. #485: a list of messages says in `total` how many
there are, and the text of `limit` says so. #486: without `--json`, `messages`
answers in text for a person. #494: erasing a turn takes its prompt out of the
session's document as well. The replay comparison first compares each listed
value with its literal as written, then replaces exactly these values and
nothing else, so any other difference fails it. `test_deltas.py` allows an
entry only on the cases and paths it names.
"""

from __future__ import annotations

import copy
import json
from pathlib import Path
from typing import Any

HERE = Path(__file__).parent
DELTAS: list[dict[str, Any]] = json.loads((HERE / "deltas.json").read_text())
DECISIONS = frozenset({"#448", "#471", "#485", "#486", "#494"})


def located(value: Any, path: list[Any]) -> tuple[Any, Any]:
    """The container holding the value at `path`, and its last key."""
    for key in path[:-1]:
        value = value[key]
    last = path[-1]
    if isinstance(value, list):
        assert isinstance(last, int) and 0 <= last < len(value), path
    else:
        assert isinstance(value, dict) and last in value, path
    return value, last


def expected_for(name: str, frozen: Any) -> Any:
    """The frozen expectation of case `name` with its listed deltas only."""
    result = copy.deepcopy(frozen)
    for delta in DELTAS:
        if delta["case"] != name:
            continue
        container, key = located(result, delta["at"])
        assert container[key] != delta["literal"], f"stale delta: {delta['at']}"
        container[key] = copy.deepcopy(delta["literal"])
    return result
