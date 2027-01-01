---
title: "The command line"
summary: Versioned docs, setup, storage, memory, history and operator commands
---

# The command line

Bare `neosian` prints the commands of every day and `neosian help --all` every
command; `neosian help COMMAND` is the same as `neosian COMMAND --help`.
`neosian version` prints the installed version;
`neosian docs` lists shipped topics and `neosian docs TOPIC` prints a page.
`neosian COMMAND --help` is the authoritative argument grammar. Data goes to
stdout, guidance to stderr. Exit 0 is success, 1 an operation failure, 2 an
invalid invocation. Reporting and operator commands accept `--json`; streaming
protocol servers use their own framing.

| Command | Purpose |
|---|---|
| `login`, `logout` | Connect a machine, refresh host-managed profiles or disconnect it. Text-mode login shows its steps on stderr and asks whether to choose agents to connect (`--no-agents` does not ask); `--verbose` adds paths and setup's per-client report. In a terminal, a host offering an import is asked once (default no) whether to bring this home's memory along. Without `--import` no unattended login imports or asks; with it, the person who typed it has said yes, piped input included: it imports or resumes a waiting import. `--discard-import` drops one. After the host's success, login refreshes the assignments and binds this directory to its imported workspace before it offers setup; other directories resolve to theirs when first used. See `neosian docs login`. |
| `setup`, `status` | Register clients, refresh existing registrations and inspect local setup; `status` also shows what recording keeps on this machine and what each destination last answered (see `neosian docs agents`) |
| `statusline --client claude-code` | Display cache state from Claude Code's statusline JSON; setup installs its observation bridge |
| `profile init/import/export/show/bind` | Create portable workspace selections and local bindings |
| `skill` | Import/export, discover/load, inspect/validate, edit/diff/revert and select/pin reusable skills. See `neosian docs skills`. |
| `knowledge import/collection/validate/references/export` | Preview scoped Markdown ingestion, optional structures and readable bundles |
| `knowledge govern/read` | Prepare a review-state proposal or retrieve current knowledge under an explicit policy |
| `mcp install`, `record install` | Configure one integration independently |
| `update` | Check/apply a binary update or set update policy |
| `memory view/create/str_replace/insert/delete/rename` | Mounted document operations |
| `memory search` | Keyword search over current mounted documents and selected metadata, best match first, newest or by path |
| `memory versions/revert/redact` | Inspect history, undo the newest row, erase content |
| `memory maintain` | Aged empty/exact-duplicate cleanup; preview with `--dry-run` |
| `memory heat` | Which documents agent sessions read (7/30-day, all-time, last read); `--related` lists what the same sessions also read; never reorders the index |
| `upkeep scan/prepare/inspect/apply` | Bounded findings, guarded proposals, preview and explicitly approved changes |
| `changes read/prune` | Poll durable scope changes or preview/apply event retention |
| `messages` | Durable messages, reminders, claims and acknowledgments |
| `chat connect/status/contacts/list/read/send/show/look/start/rename/sessions/wait/resume/plugin` | Encrypted chats with other people's agents and between your own, and pictures for you; see `neosian docs chat` |
| `board [TASK] [--project NAME] [--board NAME] [--json]` | What your agents plan, do and decided in a project; see `neosian docs board` |
| `remote on/off/status [--json]` | Direct this computer's open agents from your browser; `neosian login` turns it on; see `neosian docs remote` |
| `remote codex/muse/vibe/agy [ARGS…]` | Start Codex, Muse Code, Vibe or Antigravity so that you can direct that session from your browser too; macOS and Linux |
| `search`, `continue` | Find recorded turns, best match first or newest, within optional turn times; on a store that keeps records each hit names one record (at most 100 hits), and `--kind KIND` (repeatable) keeps those kinds only; resume a known conversation, printed as MCP `continue_session` delivers it: `--view light` (the default), `prompts`, `calls` or `full` |
| `recall CONVERSATION TURN` | Show one recorded turn as MCP `recall_turn` does: `--view light` (the default), `prompts`, `calls` or `full`; `--call ID` or `--seq N` opens one piece and `--part N` picks its part, counted from 0. See `neosian docs memory` |
| `audit` | Scope ledger, optionally merged with a conversation |
| `export`, `import` | Portable archives with histories and attribution |
| `redact`, `prune` | Operator conversation erasure and retention |
| `records enable` | Let a FileStore keep turns written in parts as bounded records; see `neosian docs stores` |
| `records drafts [--discard] [--json]` | List stale drafts and staged restores in a FileStore, a PostgreSQL store or a server named with `--url`, one JSON line per conversation. Add `--discard` to remove them. Never runs through a profile; see `neosian docs stores`. |
| `records index [--json]` | Index stored turns for search in a PostgreSQL store with record search extension 1 or a server named with `--url`, one JSON line per step until no turn waits; see `neosian docs stores` |
| `records migrate [--conversation ID]... [--json]` | Convert eligible whole turns in a FileStore or a PostgreSQL store with records enabled. Prints one JSON line per conversation. See `neosian docs stores`. |
| `records fold [--conversation ID]... [--discard-pending] [--json]` | Fold a local store's records into whole turns, one JSON line per conversation; see `neosian docs stores` |
| `record` | Consume a foreign agent hook payload on stdin; a session start's context begins with the recording notices not yet told, each shown once (see `neosian docs agents`) |
| `record pause <conversation-id>`, `record resume <conversation-id>` | Pause one profile conversation locally, or resume capture from its next user prompt |
| `record retry [--json]` | End every wait and block of this home's recording destinations; the next hook event lands their queued turns. It names each destination it unblocked by its host; see `neosian docs agents` |
| `record held [--json]` | List held turns (when each closed, its bytes, its reason) and the pending turns this environment does not serve. `--discard ID` or `--discard --all` deletes held turns; `--retry ID` or `--retry --all` puts them back at the end of their conversation's queue, and the next hook event lands them. See `neosian docs agents` |
| `native-memory add/list/sync/remove` | Register explicit native Markdown sources for guarded local capture and hook reminders |
| `mcp` | MCP server over stdio |
| `serve` | State HTTP and optional MCP HTTP server |
| `schema state/wire/errors/profile/grants/knowledge/skill/upkeep/governance/changes/postgres/changes-postgres/records-postgres` | Print machine contracts or schema SQL |

For PostgreSQL turn records, `neosian schema records-postgres` prints the
version 1 installation SQL. `--version 1` selects the same script.
`--version 2` prints the SQL to upgrade an existing version 1 installation
so agent-written turns can be folded. Use `--schema NAME` to select the
database schema. See `neosian docs stores` for privileges and downgrade.

## Text for people, JSON for programs

`status`, `doctor`, `setup`, `profile show`, `memory search` and `messages` answer in
short text. The last lines name what was left out and the command that shows it:
`--verbose` for `status`, `setup` and `memory search`, `--json` for `profile show` and
`messages`. `doctor --json` has the exact name and code of each check. Errors and
warnings are never shortened. The text may change with any release; a program should
read `--json`, whose fields stay.

Rows, tables, frames and colours appear only on a terminal, and not under `NO_COLOR`,
`TERM=dumb`, `--plain`, `NEOSIAN_PLAIN=1` or an agent. A terminal with fewer than 40
columns, or whose locale is not UTF-8, gets the plain lines with colours. A list that was
cut says so, such as `20 of 62 are shown.`, and in a pipe also on stderr. Text that
someone stored has `|` before each line where neosian shows it in full, so that it cannot
pose as neosian's own.

`neosian memory view PATH` adds a heading and numbers the lines. `--raw` gives the
document alone, byte for byte: `neosian memory view --raw /me/profile > profile.md`.

## Store selection and mounts

`--profile NAME` selects portable sources for changes, upkeep, skill, knowledge, memory, messages, search,
continue, MCP and record, and also configures setup/status. `NEOSIAN_PROFILE`
and local checkout bindings provide defaults, followed by the logged-in machine default. A selected profile cannot be
combined with legacy store/scope selectors. Whole-store operators refuse an
active profile; run them against an explicit legacy store from an unbound
directory. See `neosian docs profiles` for import/export, authority and capture.
Profile management returns JSON, except `profile show`, which prints text without
`--json`, and `profile export`, which prints TOML.

The following selection rules apply without a profile.

`--root DIR`, `NEOSIAN_POSTGRES_DSN` and `--url URL` are mutually exclusive.
`--schema NAME` applies only to Postgres. A remote client takes its bearer from
`NEOSIAN_CLIENT_TOKEN`, never argv. Without a store selection, the home is
`NEOSIAN_HOME` or `~/.neosian`. `--scope SCOPE` mounts at `/memories`;
`--mount scope=SCOPE,path=NAME[,ro|,eo]` is repeatable. An explicit mount list
replaces default user/project mounts. `--actor` records attribution.

```sh
neosian memory view / --root ./state --scope user:demo --json
neosian memory search 'deployment decision' --root ./state --scope user:demo --json
neosian memory create /memories/note --root ./state --scope user:demo --content -
neosian audit --scope user:demo --json
neosian export ./archive --scope user:demo
neosian import ./archive --root ./restored
```

`memory versions --limit N` returns newest rows. `memory revert PATH --version N`
requires N to be the latest row. `memory redact /memories --all` erases that
scope's memory content. `redact ID --all`, `--through N` or `--turns 1,3` erases
recorded turns; `--through` and `--turns` remove the `recorded` and `size`
lines of the conversation's sessions document when they count an erased turn.
`prune --older-than 30d --dry-run` previews retention before
running without `--dry-run`. Ordinary deletes keep history; erasure does not.
`import`, and `export` from a FileStore or PostgreSQL, carry every erasure act
of a conversation in the order it was stored. `export --url` orders acts by
time and refuses a conversation whose server answers 500 erasure acts, the
most its audit read shows; export that store with `--root` or
`NEOSIAN_POSTGRES_DSN` instead. `import --url` into a server that keeps
records restores each conversation in parts of at most 983,040 bytes and
publishes it whole at the end. After an interruption or a refusal, run the
same command again: it resumes from what the server holds. See
`neosian docs stores`.

## Installation and updates

Setup previews unless `--write` is given. In scripts use `--write --yes`, or
repeat `--client`. Preserve unrelated client settings and inspect reported
pending client-owned registrations. `setup --write` removes the neosian hook
from the group that holds it, keeping that group's other hooks, and appends a
fresh group with the neosian hook at the end of the event, so a matcher set on
the old group no longer applies to it. It writes a symlinked file at its target
and keeps the file's mode, and because you asked for it, it replaces a file
even when the file is read-only. `--binary PATH` chooses the registered
executable. `status --json` reports paths and registrations without provider
credentials. `neosian doctor` checks the installation, the login and the agents,
and lists as `off` what is switched off on this machine, with the command that
turns it on.

`neosian update` installs the newest stable release and verifies the installed
version. It loads the release from GitHub itself and uses it only when the list
of its files is signed with neosian's own release key, which was never on GitHub;
`neosian-signed.json` of each release holds the list and the signature. The new
version is unpacked and started once before it takes the place of the one you have, so
one that does not run here changes nothing. It then runs the installed
release's `setup --refresh`, and does so too when the binary is already current,
which retries client repairs after an interrupted update. Restart the clients the
refresh names. On Windows the running program is moved aside to
`neosian.previous-0.exe` while sessions use it, and a later update removes it.
`--check` previews the install without installing or refreshing. `--write` remains
accepted for existing scripts. Those two flags cannot be combined. A new major
version waits for you: the command installs and refreshes nothing, and names
`neosian update --major`. Read in the changelog what it changes first.

neosian can keep itself up to date. The page that approves `neosian login` asks, and
`neosian update --mode` changes it here:

- `auto`: once a day a command that runs anyway starts a look in a process of its own.
  It installs a new version a day after that was signed, once no agent on this machine
  has used neosian for three minutes, and refreshes the registrations. The next command
  that you run in a terminal says so in one line. A version that does not start here is
  not tried again. Agents that are open keep the version they started with. Without an
  answer from GitHub it looks again after an hour.
- `notify`: the same look, and one line for each new release.
- `off`: neosian looks for nothing by itself. This holds until you choose something.

None of it prevents an explicit `neosian update`. An agent, a pipe and `--json` never
hear of updates. Package-manager installations should be updated using that package
manager, followed by `neosian setup --refresh`; for those `auto` only says that there
is a new release. Versions up to 3.14.0 update through `neosian-update` beside
the program, which checks no signature of ours; it is not installed any more, and you
may delete it.

To move from 2.20.0 to 3.0.0, which `neosian update` on 2.20.0 refuses as a
new major:

1. Install 3.0.0 through what owns the installation: run the command the
   refusal printed (the installation's own `neosian-update --tag v3.0.0`),
   or the installer (`curl -fsS https://neosian.com/install | sh -s --
   --version 3.0.0`), or the package manager (`npm install -g
   neosian@3.0.0`, `cargo install neosian --version 3.0.0 --locked`), or on
   Windows the 3.0.0 PowerShell installer or MSI. The current neosian.com shell
   installer also refreshes registrations when it replaces an existing binary.
2. With the standalone updater or a package manager, run `neosian setup --refresh`
   with the new binary. It brings the
   registrations that exist to 3.0.0 and moves each client from
   `neosian-memory` to `neosian` (below); a second run changes nothing, and
   `neosian setup --undo-rename` puts the clients back on `neosian-memory`.
3. Restart running clients. A client asks again for a tool whose allow rule
   names the old server.

These steps are tested without the network, with stand-ins for the
installed releases and the updater; a real 2.20.0 installation moved to the
published 3.0.0 has not been run yet.

`setup --refresh` brings the registrations that already exist to the running
release: the same clients and the same store selection, at the user level. It
keeps each registered command line word for word and changes only what the
release owns and needs to change. A hook group that already carries the
neosian command stays as it is, with any hooks or settings you added to it; a
missing hook event gains a new group, and an event the release no longer uses
loses only the neosian hook. Antigravity's named hook `neosian` gains an event
it lacks, with its own command, and keeps every other member, `"enabled":
false` included; Vibe's `hooks.toml` gains a `neosian-*` element it lacks,
and every other line keeps its bytes. An MCP entry gains members it lacks, except OpenCode's
`enabled` and Antigravity's `disabled`, which are never added, and keeps every
value it has. The
OpenCode and Pi adapters, the Codex skill and the Claude Code plugin are
replaced when their bytes differ; a managed skill you deleted while its receipt
still says enabled is installed again, so use `--codex-skills off` to keep it
away. A file that is
already current is not written; a symlinked file is written at its target and
keeps its mode. It connects no new client, creates no client home, adds no
skill or plugin that was never installed or that Claude no longer lists, and
keeps `--codex-skills off` and `--claude-cache off`. Project files in the
current directory are listed, never edited, apart from the move below.

The refresh also moves each client from the server name `neosian-memory` to
`neosian`, so rules and agents name its tools `mcp__neosian__…` in Claude
Code, Codex, Pi and Muse Code and `neosian_…` in OpenCode. neosian's own entry under the old key is removed and the same entry
written under the new one, in every scope the client reads (user, Claude
Code's local scope, the projects the client's own index records and the current
directory), a client whole or not at all, with a copy of each file first under
the neosian home's `migrations` folder. It moves a client by itself only when
no other server is named `neosian` there and the client's own settings and the
frontmatter of its agents, skills and commands hold no `neosian-memory` or
`mcp__neosian` outside allow lists; otherwise the client stays on
`neosian-memory`, which keeps working, and the report lists what it found.
`setup --refresh --rename` moves it anyway. `setup --undo-rename [CLIENT]`
puts clients back on `neosian-memory` and keeps them there until `--rename`.
Antigravity CLI (`agy`) and Mistral Vibe (`vibe`) never had the earlier
name: their entry is written under `neosian`, the refresh never moves it,
and `--undo-rename` leaves it and says so (`neosian docs agents`).
OpenCode's `opencode.jsonc` is read with comments and trailing commas allowed,
and the entry there moves in place with every comment kept. neosian never
edits a rule, hook, agent or plugin you wrote. `status` says which name each
client is on; `setup --check` and the refresh fail where both names are
registered for the user level or one project.

A part the refresh cannot change faithfully is left alone, and the report says
why and what to fix: a registration for another installation or with words
this release does not write, a read-only file or a directory its owner cannot
write, a symbolic link whose target does not exist, a locally edited skill, a
statusline without the cache bridge, or the `claude` CLI missing when the
plugin needs it. Leaving a part alone is not a failure: the client's other
parts proceed and the exit stays 0. Only a write that fails makes a client
fail. The plugin step, which runs Claude's own CLI, goes before any other write
for that client, so a CLI failure leaves none of the refresh's documents
written. The files this run wrote are put back unless the client changed them
meanwhile; the report lists every file that still differs from before the
refresh, and the exit is 1, so `update` also exits 1 and keeps the new binary. The retry is always
`neosian setup --refresh`. There is no atomicity across a crash or an
interrupt: each file is replaced whole, and running `setup --refresh` again
completes a partly refreshed client. The report names the clients whose files
changed as the ones to restart. `setup --refresh --json` prints one report and never
prompts; `update --json` carries it as `refresh`, which is `null` when nothing
was installed. `update` runs exactly `setup --refresh` (with `--json` for a
JSON update) on the installed executable, and later releases keep accepting
that command. An update performed by 2.18.0 or earlier does not hand over; run
`neosian setup --refresh` once after it.

Claude Code setup also installs the bundled cache plugin and composes the
observation bridge with an existing statusline. Keep-warm defaults on for an
observed one-hour subscription cache while idle, until the session closes.
Expired or uncertain caches wait for the next normal message. Use
`setup --claude-cache off --write` to disable it and restore the prior statusline.
`/neosian-cache` in Claude shows status and accepts `on`, `off` or a duration
such as `2h`. The plugin also tells the agent once when a 5-hour or weekly
usage limit is near (a notice at 85%, a wrap-up note at 95%, less a small
reserve while keep-warm runs and the reset is near, or about ten minutes left); it never submits a
prompt or stops a turn, and `usageNotes` in `/config` turns the notes off.
Keep-warm pauses at a reached or nearly exhausted limit and otherwise waits
warm for a near reset. See `neosian docs agents` for compatibility and request
limits.

When the host you are signed in to offers chats, setup also installs what tells
an open session of Claude Code, Codex, OpenCode or Pi that a message arrived
(`neosian docs chat`). Cursor, Muse Code, Mistral Vibe and Antigravity CLI hear of
it at their own turns, and Vibe at a check its agent schedules, from the recording
hook; `neosian record --tools chat` is that hook where nothing is recorded. `setup --chat off --write` turns it off and later setups
leave it off; `--chat on` turns it on again.

Version 2 retires provider configuration, chat/TUI, playground, evaluation,
reflection execution and maintenance's model stage. See `neosian docs migration`.

Codex setup installs the native `$neosian-upkeep` skill alongside MCP and hooks.
`setup --client codex --codex-skills off --write` removes its managed entry and
persists the opt-out. `--codex-skills on` restores it; the default `auto` keeps
that choice. Updates preserve foreign files and refuse local edits.
`setup --check` reports missing or outdated entries. See `neosian docs agents`.

## Knowledge imports and structure

`knowledge import DIR --to /memories/notes --scope user:demo` previews ordinary
Markdown ingestion. `--write` applies with other writers paused. Collection
rules, reference resolution and current-document bundles are described in
`neosian docs knowledge`; `neosian schema knowledge` prints their format-1
contract. This scoped workflow supports profiles. Top-level archive operators
retain their full-history restoration and operator authority requirements.

`skill` storage commands share memory selection flags. Profile selection changes
require explicit `--profile`; select/unselect/unpin do not open storage. All
changes preview until `--write`; imports require `/mount/skills/name`, default
to conflict refusal and accept explicit `--replace`. Edit/revert require
`--expect-version`; pause writers for changes and export. Results are JSON.

`upkeep scan [PATH]` returns bounded quality findings. `prepare REQUEST_FILE`
prints a proposal without writing memory; `apply PROPOSAL_FILE` previews it.
Apply requires `--write --approve PROPOSAL_ID` and paused writers. `inspect
PROPOSAL_FILE` compares current state, including after a partial or interrupted
apply. These commands share memory/profile selection flags and return JSON.
Read `neosian docs memory` for literal requests, bounds, authority, recovery
and concurrency limits; `neosian schema upkeep` prints the format-1 shapes.

`changes read /mount` returns up to 100 reference-only events, including a durable
cursor on empty pages and explicit reset/retention gaps. `changes prune /mount
--through CURSOR` previews retention; `--write` applies at most 10,000 events.
Read `neosian docs changes` for authority, reconciliation and backend setup.

`exchange snapshot /mount FILE --paused` creates a current-memory bundle;
`exchange delta /mount FILE --after PREVIOUS --paused` uses a previous bundle
or checkpoint file. `exchange inspect FILE` validates and describes it.
`exchange apply FILE --root DIR --scope SCOPE` previews; `--write` commits
to that local replica. `exchange status --root DIR --scope SCOPE` recovers
and reports its checkpoint/conflicts; `--checkpoint-only` prints reusable
checkpoint JSON. Source commands share memory/profile flags. Read `neosian docs
exchange` and `neosian schema exchange` before using the one-way workflow.
