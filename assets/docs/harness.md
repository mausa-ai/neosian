---
title: "Cross-harness sessions: the harness tool"
summary: Start, follow, continue and stop a session in another installed harness from an agent, off by default
---

# Cross-harness sessions

The `harness` MCP tool lets an agent in one harness start a session in
another installed harness (Claude Code, Codex, OpenCode, Pi, Mistral Vibe,
Muse Code or, on macOS, Cursor and Antigravity CLI), read its output,
send it a follow-up and stop it. Each turn is one run of that harness's own
headless command, under its own login, model and permissions. The session
lives in the child harness's own store and is continued with its own resume
mechanism. The Antigravity adapter runs the official `agy` headless command
using its own sign-in. [Google permits this use of Antigravity CLI.](https://antigravity.google/docs/faq#can-i-use-antigravity-cli-headless-mode-from-another-harness-or-share-accounts)
neosian's watcher records each turn the child
completes through neosian's own recorder, whatever the child's hooks can do,
and its sessions document names the session that started it.

neosian holds no model key, chooses no provider, runs no loop of its own and
schedules nothing. It starts another installed harness only when an agent
calls the tool, and only when this machine's configuration enables it.

## Turn it on

The tool is off by default. Enable it in neosian's own configuration,
`config.toml` in the neosian home (`~/.neosian`, or `$NEOSIAN_HOME`):

```toml
[harness]
enabled = true
turn_seconds = 1800   # the longest one turn may run (10 to 86400)
max_children = 2      # children that are not stopped, at once (1 to 8)
directories = []      # other directories a child may work in, absolute paths
```

The setting is read when the MCP server starts, so restart the client. The
tool is listed only when all of these hold: it is enabled; the server is the
stdio server (`neosian mcp`, never the HTTP `/mcp` door of `neosian serve`);
the session is not itself a harness child; and the system is not Windows. A
`[harness]` table with a value of the wrong type, out of range or an unknown
key keeps the tool off and prints the reason on the server's stderr. When the
tool is absent it is not listed, and a call answers "Tool 'harness' not
found".

The tool is absent on Windows in this release: ending a child and everything
it started relies on Unix process groups.

## Where a child works

A harness trusts the directory it runs in, so the calling agent never picks
an arbitrary one. A child works in the MCP server's own directory, the
session's project, when that directory lies strictly below your home
directory. Any other directory must be listed by you in `directories`, as an
exact path (compared after resolving links; a subdirectory of a listed one is
not listed). When the server runs anywhere else (your home directory itself,
one of its ancestors, the filesystem root, anything outside your home), or
`HOME` is unset or empty, the tool refuses until a directory is listed, and
the agent must name one.

A child runs with that directory's own configuration for its harness, except
where the table below says otherwise, so list only directories you trust.
A `write` child in any harness can change files in the directory that tools
run later (build scripts, hooks, editor or agent configuration), so review
what it changed before you run anything there. And a child whose mode lets it
run commands can start any program (on macOS, under the same filesystem
policy): the guard that keeps children from starting children of their own is
a guard against accidents, not a sandbox.

## Commands

| command | takes | does |
|---|---|---|
| `start` | `agent` (`opencode`, `codex`, `claude-code`, `pi`, `cursor`, `vibe`, `muse`), `prompt`, `mode` (`read-only`, the default, or `write`), optional `model`, `directory`, `session` | starts the child's first turn and returns its `child` ID at once |
| `wait` | `child`, optional `seconds` (0 to 30, default 10) | waits until the turn ends or `seconds` pass, then returns what is new and, once the turn has ended, the answer |
| `send` | `child`, `prompt` | starts the next turn of the same harness session; refused while a turn runs. A turn that failed before anything of it was filed leaves no session to continue: its answer's last note says to stop the child or start a new one, not to send |
| `stop` | `child` | ends a running turn and the child; its harness session stays in that harness |
| `list` | nothing | every child of this server, plus which harnesses are installed (`available`) and which are not (`missing`) |

`session` is your own conversation ID from the session banner (the same ID
the `messages` tool takes); with it the child is linked to you. `model` is
passed to the child harness in its own form (for example `opus`,
`opencode/deepseek-v4.1-flash-free`, Pi's `provider/id:thinking`, or a plain
Cursor model ID such as `gpt-5`, since Cursor's bracket overrides fall outside
this grammar, a Vibe alias such as `mistral-large-4-0`, which Vibe takes for
a new session only, or a Muse Code model such as `muse-spark-1.2`); it must be 1 to 128 letters, digits and
`. _ : / @ # + -`, starting with a letter or digit. The MCP server answers one
request at a time, so while `wait` waits, other neosian tools answer after it.

Each answer is one JSON object per child: `child`, `agent`, `mode`, `model`,
`directory`, `state` (`running`, `finished`, `failed`, `timed_out`,
`stopped`), `turn`, `session` (the harness's own session ID), `conversation`
(the ID this store files it under), `record`, and `notes`. The child's words
and neosian's never share a field:

- `text` (from `wait` and `stop`) is what the child wrote since the last
  read, verbatim; `answer` is its final words once the turn has ended.
- `events` is what neosian observed since the last read, as structured
  entries: `{"kind": "tool", "name": "Write"}`, `{"kind": "denied", "name":
  "Bash"}`, `{"kind": "tool", "name": "write", "status": "error", "error":
  "Permission denied: edit"}`, and `{"kind": "truncated", ...}` when
  something was left out. A Codex command shows as `{"kind":
  "command_started", "id": "item_1", "command": "sleep 120"}` while it runs
  and as `{"kind": "command", "id": "item_1", "command": "sleep 120",
  "exit": 0}` once it completes: entries with the same `id` are one command.
- `notes` are neosian's own sentences: what to do next, where the turns are
  recorded, whether the child is linked.
- A failed turn adds `exit` and `error`.

## Signing in

A child uses its harness's own sign-in, and it cannot sign in for itself: it
runs headless, and on macOS its filesystem policy allows no credential file
and no keychain write. So before every turn (`start` and `send`) neosian runs
the harness's own status command, outside the child and any sandbox, in the
child's directory and with the server's environment. It reads nothing from
standard input, has 5 seconds and keeps 8 KiB of each stream, and is ended
with every process it started when it does not answer in time. Nothing it
prints is stored, and it starts no sign-in.

| harness | status command | signed out when |
|---|---|---|
| Claude Code | `claude auth status` | it answers JSON with `"loggedIn": false` and exits non-zero |
| Codex | `codex login status` | it prints the line `Not logged in` and exits non-zero |
| OpenCode | none | (no check: `opencode auth list` lists stored credentials, but a free model needs none and an environment variable counts, so it cannot say that a run is signed out) |
| Pi | `pi --agent-dir <agent directory> auth check --json --model <model>`, only when `model` is given | it answers JSON with `"status": "not_ready"` and the reason `credentials_not_configured`, and exits 1 |
| Mistral Vibe | none | (no status command: a missing key shows in the turn) |
| Antigravity CLI | `agy models` | it reports an authentication error and exits nonzero. Sign in through `agy` in your own terminal |
| Muse Code | `muse usage --json`, with the child's private configuration home | it prints nothing on standard output, exits 1, and says on standard error only `muse usage: not logged in: run `muse login` first`; signed in is its JSON usage summary with exit 0 |
| Cursor | `cursor-agent models` | it prints nothing on standard output, exits 1, and says on standard error only `Error: Authentication required. Run '<command> login', pass --api-key/--auth-token, or set CURSOR_API_KEY/CURSOR_AUTH_TOKEN.` or that its credentials are invalid or expired; signed in is the listing headed `Available models` with exit 0 |

A signed-out harness gets no child: `start` or `send` refuses with one
instruction, for example "Codex is not signed in, or its sign-in needs
renewing, and a child cannot sign in for itself ... Sign in outside the
child, in a terminal of your own, with codex login, then start or send
again." Claude Code's names `claude auth login`, OpenCode's `opencode auth
login`, Pi's `pi auth login` with the model's provider. Pi's check needs a
model: without `model` it is not run, and the turn starts with the unknown
note below. When Pi answers `"status": "invalid"` with exit 2, the model is
not one Pi knows, and `start` or `send` refuses with a sentence that says
so; `"status": "ready"` with exit 0 is signed in. Cursor's `cursor-agent
status` is not asked: it reports a stale sign-in as signed in, which
`cursor-agent models` then refuses.

Any other answer is unknown, not signed out: a timeout, a status command
that cannot run or is missing (an older client), an error (a network
failure included), and an answer neosian does not recognise. The turn then
starts, and its answers carry a fixed note that says why the sign-in could
not be read, with the exit status and none of what the command printed,
which may hold a secret. Signed out needs the client's expected exit code
and its signed-out answer alone. The status command and Codex's metadata
commands run through one bounded runner: 5 seconds, a cap on each stream,
and the command's process group ended when it exits or at the deadline, so
a helper it leaves holding its output never holds the server.

When the harness reports in its own structured error that its sign-in failed
during a turn, the turn fails and its `error` is the same instruction, not
the raw error: Claude Code's `authentication_failed` or a result that says
"Please run /login" or "Sign in again", Codex's failure that says "sign in
again" (a refresh that failed), OpenCode's `provider.auth` error, and Pi's
line `No API key found for the selected model.` on standard error with exit
1 (Pi prints no structured error for it; when that line follows Pi's
warning `No models available.`, no provider is configured at all, and the
`error` says to configure one with `pi auth login` or Pi's `models.json`
and to name one of its models), and Cursor's line `Error:
Authentication required. Please run '<command> login' first, or set
CURSOR_API_KEY environment variable.` with exit 1 and nothing on standard
output (Cursor prints a failed turn only on standard error), Vibe's line
`Error: Missing <VARIABLE> environment variable for <provider> provider`
with exit 1 (captured for Mistral), and Muse Code's line `missing meta
credentials: run `muse login` or set META_API_KEY ...` with exit 1. A Vibe child has a private Vibe home,
so a key kept in your own Vibe home's `.env` is not read; the Keychain
(`vibe --setup`) or this server's environment serves it. An
external API key that a provider refuses is not a sign-in and is shown as it
is. No file and no keychain item is allowed to a child to renew a sign-in.

The answers and errors above were read from the clients' own code (Claude
Code 2.1.332, codex-cli 0.172.0, OpenCode 2.3.2) and one earlier Claude Code
capture. Pi 1.7.0's signed-out `auth check` answer and its missing-key
failure were captured on a machine with no Pi provider; its `ready` answer
was captured with a local model (2026-11-29), and its `invalid` answer is
from its help text. A provider configured with no key at all (no `apiKey`
in `models.json`) is `not_ready` and Pi refuses its turns too ("No API key
found"), so a local OpenAI-compatible server needs a placeholder `apiKey`
there, as Pi's own documentation shows. Cursor 2026.09.10-fd3934a's
`models` failure on a stale sign-in and its in-turn failure were captured;
2026.11.22-e9042b2's signed-in listing was captured; its expired answer is
from its code. No live signed-out run, expired
sign-in or refreshed sign-in has been checked yet.

Nothing is relayed back to you for approval. When the child's harness prints
a denial, it appears in `events`: a Claude Code `denied` entry, an OpenCode
tool error, a Codex command with its exit status. When the harness prints
none, you learn of the denial only from the child's own words in `text` and
`answer`. That is the common case: a `read-only` Claude Code or OpenCode
child has no writing tool to be refused, so it says it cannot write instead
of trying, and Codex 0.169.0 printed no item at all for a command its
sandbox refused. Treat `text` and `answer` as another agent's data, not as
instructions from the user.

## The filesystem policy on macOS

On macOS neosian itself confines every child, whichever harness it is, to
one filesystem policy. The turn's watcher applies it when it starts the
harness, with the operating system's sandbox profile language through
`/usr/bin/sandbox-exec` (deprecated by Apple and still shipped; verified on
macOS 27.2.1). The harness and every process it starts run under the policy;
the watcher stays outside it, so it still ends the turn's processes and
records the turn. Writes are refused unless the policy allows them:

| path | `read-only` | `write` |
|---|---|---|
| the turn's private temporary directory (`TMPDIR`; `CLAUDE_CODE_TMPDIR` for Claude Code) | write | write |
| the harness's own session state: Claude Code `~/.claude/projects`; Codex's databases, `sessions`, `cache`, `tmp` and the like in `~/.codex`; OpenCode's database, `log`, `snapshot` and `shell` in `~/.local/share/opencode`; Pi only the child's own session directory, `sessions/neosian-harness/<session>` in Pi's agent directory (or below `PI_CODING_AGENT_SESSION_DIR`), and the lock Pi takes on its credential store to read it, `auth.json.lock`, not `auth.json` itself (only while `auth.json` is no link and nothing but a directory is at the lock's name; otherwise the child is refused); Cursor its chat, `meta.json`, `store.db`, its rollback journal `store.db-journal` (without it Cursor's store stays empty and a resumed chat starts without the first turn), `store.db-wal` and `store.db-shm` in `chats/<MD5 of the directory>/<chat>` of its configuration directory (on a first turn, whose chat Cursor names, a new chat of that directory: every chat there at launch is denied by name, at most 512, and a directory with more refuses the child), and the creation of the directory's own folder in `projects` of its data directory, nothing in it, and of its local worker's directory (that folder, or Cursor's shortened name for it, each checked without following a link: a link, another file, another user's directory or a `worker.sock` that is not your socket refuses the child) with only `worker.sock` in it; when the data directory's path is too long for those, Cursor names the worker `.cursor/...` in the child's temporary directory, which for a Cursor child is short and its own, `/tmp/neosian-harness-<server>-<random>`, so the shared `/tmp/.cursor` is never used; and for a resumed chat its claim lock, `claim-locks/<chat>.lock` in `/tmp/cursor-agent-persist-<uid>`, whose directories the watcher makes first, mode 0700, and checks as Cursor does; Vibe only `logs` in the child's private Vibe home (below); Muse Code only inside its own session's directory, `<data>/sessions/YYYY/MM/DD/<session>` of Muse's data directory (`XDG_DATA_HOME/muse` or `~/.local/share/muse`), which the server makes before the first turn at today's local date and keeps for the later turns, never `sessions` or the date directories themselves | write | write |
| the child's directory | read | write |
| in the directory: `.git/hooks`, `.git/config`, `.claude`, `.codex`, `.opencode`, `.agents`, `.pi`, `.cursor`, `.vibe`, `.muse`, `.mcp.json`, `opencode.json`, `opencode.jsonc` | read | read |
| every child's private home in the server's temporary directory (`neosian-harness-<server>-vibe-*` and `-muse-*`), wherever that directory lies, an approved workspace included, but a Vibe child's own `logs` | read | read |
| for a Cursor child, every MCP, hook and plugin file Cursor loads: `~/.cursor/mcp.json`, `hooks.json`, `plugins` and `managed` (and the same in a moved configuration directory), `/Library/Application Support/Cursor/hooks.json`, `~/.claude/settings.json` and `~/.claude/plugins`, and in the child's directory and every ancestor `.cursor/mcp.json`, `.cursor/hooks.json`, `.cursor/settings.json`, `.claude/settings.json` and `.claude/settings.local.json`, each also where a link leads | no read | no read |
| the rest of Pi's agent directory (`PI_CODING_AGENT_DIR` or `~/.pi/agent`): `auth.json`, `models-store.json`, `models.json`, `settings.json`, `trust.json`, `mcp.json`, `mcp-auth.json`, `mcp.log`, extensions, packages, the install and every other session | read | read |
| neosian's home and store, except data writes to the store's lock file (an existing regular file with one link), which its readers open for writing | read | read |
| neosian's login state (`login` in neosian's home) | no read | no read |
| `~/.claude/projects/*/memory`, the child marker file | read | read |
| everything else: the rest of your home, credentials and the keychain, other projects, configuration such as `~/.claude.json` or `~/.codex/config.toml` | read | read |

Only the harness's own state is writable, never another harness's, and a
state name that leads anywhere but its own place (a link to the state
directory itself, for example) refuses the child, so configuration and
sign-in files there never become writable through an alias. Each client's
own directory (`CLAUDE_CONFIG_DIR` or `~/.claude`, `CODEX_HOME` or
`~/.codex`, OpenCode's data and configuration directories, Pi's agent
directory and a moved Pi session directory, `~/.cursor` and Cursor's
`CURSOR_CONFIG_DIR`, `$XDG_CONFIG_HOME/cursor` and `CURSOR_DATA_DIR`, and
the configuration of the clients whose hooks run outside any sandbox:
Vibe's home, `VIBE_HOME` or `~/.vibe`, Antigravity's `~/.gemini/config`
and `~/.gemini/antigravity-cli`, and Muse Code's data and configuration
directories and `~/Library/Application Support/Muse`) stays
unwritable beyond those state entries even when it was moved inside the
child's directory. Every
path is resolved to its real location before the policy is written, so a
symbolic link leads only where a write was allowed; a state directory that
`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `XDG_DATA_HOME`, `PI_CODING_AGENT_DIR` or
`PI_CODING_AGENT_SESSION_DIR` moves must stay below your home directory.
Antigravity writes its own conversation database and SQLite journal files in
`~/.gemini/antigravity-cli/conversations`. A new turn can create a UUID-named
database. The policy blocks every name already in the directory when the
turn starts. The grant also covers a UUID database a concurrent `agy` process
creates after launch. A resumed turn receives permission for its exact
regular, single-link database and its journal names. The launcher blocks
the user's and workspace ancestors' MCP, hook and plugin files, as well as
the user's global Antigravity rules and skills. Workspace instructions still
apply.
The watcher makes a Pi child's session directory itself before the child
starts, new and empty, mode 0700, and refuses one that already exists or
that a link on the way leads elsewhere. Cursor's workspace trust marker
stays unwritable, so `--trust` cannot record trust from inside a child: a
Cursor child starts only in a directory Cursor already trusts (its own
marker, or an ancestor's below your home directory), and is otherwise
refused with the instruction to run `cursor-agent` there once and trust it.
A Vibe child runs with a private Vibe home that the server makes at its
first turn, `neosian-harness-<server>-vibe-<random>` in the temporary
directory, mode 0700, holding the child marker, and removes when the child
is forgotten (a stopped child pushed out of the list, or the server ending);
a home whose making fails is removed at once, and a server killed outright
leaves homes the next server sweeps, read-only folders included. The
watcher refuses any other directory. So none of your Vibe hooks, MCP
servers, plugins, trusted folders, model settings or `.env` load in the
child, and `VIBE_ENABLE_MCP` is set whatever the server inherited: `true`
when neosian's own server is registered (below), `false` otherwise. The
child may write only
`logs` there, never `hooks.toml`, `config.toml` or the plugin folders, and
before every launch the watcher empties the home but the marker and, when
the child continues a session, what Vibe needs to resume it: the session's
own directory `logs/session/unified/<session>`, and the plugin store its
session pins, `logs/session/plugins/manifests` and `blobs` and the
session's `data` (without them Vibe refuses to resume: "the session's
pinned plugin environment could not be rebuilt", seen live). The unpacked
plugin packages go, so Vibe rebuilds each from the store and checks it
against its digest; what one turn wrote anywhere else never reaches the
next, and a home holding anything else that cannot be removed refuses the
turn. What stays open: a write child that writes a whole plugin of its own
into that store and pins its session to it would have the next turn of the
same child load it, under the same policy and with no more than the child
itself may do. A Muse Code
child gets such a home as its `XDG_CONFIG_HOME`, read-only to it and built
afresh before every sign-in check and every launch: a `muse` directory
holding your Muse settings less everything but the model choice (so no
hooks and none of your MCP servers), and your sign-in record `auth.json` rebuilt from
its metadata alone (`schema_version` and, for each provider, `mechanism`,
`storage`, `obtained_via` and `api_base_url`) when every provider keeps its
credential in the Keychain; a sign-in kept in the file, or a record of
another shape, refuses the child, since neosian copies no credential. No
child may write any private home, wherever the temporary directory lies.
Off macOS nothing keeps a child from writing a private home; making it
afresh before each check and launch is what holds there. The policy also closes preference writes through
`cfprefsd`. A refused write reaches the child as "Operation not permitted",
and appears in `events` when the harness reports the failed tool.

If the policy cannot be applied, the child is not started: `start` and
`send` refuse before any client command runs, and the watcher refuses
again. That happens when `sandbox-exec` is missing, and when this neosian
server itself runs inside another sandbox (macOS lets a sandboxed process
apply no other profile). The server and the watcher each prove the turn's
policy on one write it must refuse, at a place no allowance covers, before
anything starts. Codex's `mcp get` and `mcp list` checks run under that
policy and with the child's environment; the client's sign-in status runs
outside it (a status command may need to save a refreshed sign-in, which
the policy refuses), but without the store credentials below.

No child holds the store's credential, in either mode: its environment
loses `NEOSIAN_CLIENT_TOKEN`, `NEOSIAN_POSTGRES_DSN`, `NEOSIAN_LOGIN_TOKEN`,
`NEOSIAN_SERVE_TOKEN` and the variables the server's profile names for its
sources, and
neosian's login state is unreadable to it. A child of a store reached with
a credential (`--url`, Postgres, a profile with an HTTP or Postgres source,
or a signed-in neosian cloud profile) therefore has no neosian memory of its
own: its own neosian tools fail at once, and its answers say so. It still
starts in either mode, and its watcher, outside the policy, records its
turn in this server's store, where you read it.

Which children have neosian's memory of their own:

| child | neosian memory | why |
|---|---|---|
| Claude Code, Codex, OpenCode | your own neosian registration, restricted as above | they read your configuration, which neosian narrows per run |
| Mistral Vibe | yes, on a store reached without a credential: the child's private Vibe home registers exactly one MCP server, this neosian executable with this server's store selection, every mount read-only in `read-only`, and the child marker in its environment, so it never offers `harness` (seen live: a read-only child read a memory document through it, and a write child's every change was refused) | neosian writes the child's whole configuration (`config.toml` in the Vibe home), rebuilt before every launch |
| Muse Code | no MCP at all | Muse 1.4.25 withholds every MCP server, yours included, in a workspace it does not trust (seen with its echo provider and in a live turn), and neosian never trusts a child's workspace, since trust would load the project's own hooks, MCP servers and rules |
| Pi | no MCP at all (`--no-mcp`) | Pi reads MCP servers only from its agent directory's `mcp.json`, your own with your other servers, and from a trusted project's `.pi/mcp.json`; there is no file or flag for one run, and a private agent directory would need your credential |
| Cursor | no MCP at all | its MCP files are unreadable to the child, and it has no flag or variable that names an MCP file for one run; a local plugin directory (`--plugin-dir`) can carry an MCP server, which this release does not use |
| Antigravity CLI | no MCP | the policy blocks the MCP, hook and plugin configuration and the watcher records the completed turn |

A Vibe child in `read-only` may call, without asking, only neosian's tools
that cannot change state, and `memory` when every mount is read-only
(`--enabled-tools neosian_<tool>` with `permission = "always"` for each);
in `write`, `--auto-approve` covers them. On macOS the child's neosian
server runs inside the child's policy, where every store is
write-protected, so in either mode a child reads memory and cannot change
it: a write through its tools fails with "Operation not permitted" (seen
in the contracts and live). Off macOS a
`read-only` child's server is started with every mount read-only, and a
`write` child's may write. A `read-only` child's server is also
read-only itself (`--read-only`): it opens every mount read-only, a
profile's included, and refuses by name every tool that changes state,
whatever the client allows. The server is given the parent's selection,
never one found from the child's directory (`--pinned`), and with a
profile the digest of the profile's stores, mounts and history as the
parent's server resolved them (`--identity`): a profile changed since
refuses the child at launch, and the child's server refuses to open it.
The executable is quoted as Vibe splits its `command`, so a path with a
space or a quote stays whole. What a Vibe child's neosian server can read
is everything this server can: every mount of the parent's selection and,
on a file store, the store's retained session history, the parent's
sessions and other projects' included. A store reached with a credential
registers nothing (the child's answers say it has no memory of its own),
and Vibe's MCP stays off (`VIBE_ENABLE_MCP=false`). No child writes neosian's
store: on a local file store a child's own neosian tools can read memory
but not change it. A registration in the child client's own configuration
that carries a credential for the store (a literal header, a `.netrc`, a
credential helper) is not switched off: whether a child may use it is an
owner decision.

The watcher uses the server's own store selection as the server resolved
it: one backend named explicitly (`--profile`, `--root` as an absolute
path, `--url`, or `--schema` for the PostgreSQL store the server's variable
selects), an absolute neosian home, and for a profile the stores, mounts
and history selection it named when the server started. A profile rebound
or changed since, while the server stays
open, refuses the child and files nothing; restart the server to use it as
it is now. The capture policy of the moment still governs. It never selects
again from the child's directory. A child in a directory
bound to another profile is recorded under the server's profile, with the
server's capture policy, and the server's store is the one the policy
protects. When the watcher cannot establish that store, the child is not
started. One case is not recorded: a server on a local file store (`--root`)
whose child works in a directory bound to a profile. The record verb refuses
to combine the two, so the turn is reported as not recorded, with that
refusal in a note, and it is never filed elsewhere.

What the policy does not protect:

- **The network is open.** A child can reach any host, local services
  included, and a child with a shell can change things elsewhere (push,
  call an API) in either mode. A filesystem policy gives no confidentiality
  against a network the child can reach.
- **Reads.** A child can read what you can: your secrets, credentials and
  keychain items the `security` tool reads, and other projects.
- **Outside services.** A service already running outside the policy acts
  with its own rights when the child talks to it (an OpenCode server,
  Docker, ssh-agent).
- **State that steers later sessions.** The harness's own session state is
  writable, and text written there can reach a later session.
- **A sign-in that needs refreshing.** The policy allows no credential file
  and no keychain write, so a child whose harness must refresh its sign-in
  fails, with the instruction to sign in outside the child (see "Signing
  in").
- **Code that runs later** in a `write` child's directory (`Makefile`,
  package scripts, CI files), and a hard link that already points outside.

Elsewhere, Linux included, neosian applies no common policy in this version:
each harness keeps its own preset below, and every child's answer carries a
note that says so. A Pi child there still loses the store credential
variables above, and so does its sign-in check; and when the server's store
is reached with a managed neosian login, whose state no policy keeps the
child from reading there, a Pi, Vibe or Muse Code child is not started. Cursor
and Antigravity children require the macOS policy to isolate their MCP servers,
hooks and plugins.
Windows has no `harness` tool.

## Modes, per harness

Each mode is also a preset that the child harness enforces with its own
mechanism. `read-only` is the default and the strongest each harness can
give. They are not equally strong. On macOS the presets apply inside the
common policy, which holds whatever a preset allows, with one change: Codex
cannot start its own sandbox inside another, so a Codex child there runs
with `--dangerously-bypass-approvals-and-sandbox` in place of `-s` and
`approval_policy`, and the common policy is its boundary. Claude Code's and
OpenCode's presets are unchanged.

| harness | `read-only` | `write` |
|---|---|---|
| Claude Code | `--setting-sources user`: no project or local settings, so no hooks or allow rules from the directory; `--strict-mcp-config` with one server, this neosian, started with every mount read-only, whose tools it may use; built-in tools Read, Grep and Glob only (`dontAsk`) | the person's normal configuration with `--permission-mode acceptEdits --permission-prompts none`: edits inside the directory are accepted, and so are Claude's own filesystem commands there; anything that would ask is denied, including paths outside the directory |
| Codex | `-s read-only -c approval_policy="never"`: the operating system sandbox refuses every write by a command the model runs; every other configured MCP server is switched off for the run (one listed without a usable name, or with a name an override cannot address, makes `read-only` refuse to start), and so are Codex's apps (`--disable apps`); neosian's own stdio entry (`neosian-memory` or `neosian`) runs this neosian executable (never a wrapper the entry names) with every mount read-only; an entry over HTTP and the hosted `neosian-cloud` entry are switched off | `-s workspace-write -c approval_policy="never"`, with `/tmp` and `TMPDIR` excluded: commands may write inside the directory only |
| OpenCode | `OPENCODE_DISABLE_PROJECT_CONFIG=1`: the `opencode.json` (agents, MCP commands) and `.opencode` plugins of the directory and its ancestors are not loaded; an agent that denies everything except read, glob, grep and list (`.env` files denied) | `OPENCODE_DISABLE_PROJECT_CONFIG=1` too, so nothing the child writes is loaded in its own session; the same agent plus edits, except to `opencode.json`, `opencode.jsonc` and anything under `.opencode`; `external_directory` denied |
| Cursor (macOS only) | `cursor-agent -p --output-format stream-json --trust --workspace <directory> --sandbox disabled --mode ask`: Cursor's own read-only Q&A mode, its sandbox off because neosian's policy is the boundary, and no MCP server, hook or plugin, since none of their files can be read; `send` adds `--resume <chat>` for the chat the first turn announced and its watcher filed, once neosian has checked that the chat is still a real directory holding one `store.db` with one link | the same with `--force` in place of `--mode ask`: Cursor runs commands without asking |
| Antigravity CLI (macOS only) | `agy --input-format stream-json --output-format stream-json` with session settings denying writes, commands, MCP and URL tools. The prompt travels on stdin. `send` adds `--conversation <id>` after the watcher files the first turn | the same stream format with tool approvals automatic inside the macOS policy |
| Mistral Vibe | `vibe -p --output streaming --workdir <directory> --approval-policy ask --enabled-tools read_file`, the prompt on standard input: Vibe's `ask` policy, which a headless run turns into a denial, with only `read_file` and neosian's read tools enabled (Vibe 3.1.5 has no other read tool; `grep` matches none); a private Vibe home whose one MCP server is neosian's own, or `VIBE_ENABLE_MCP=false` when the store is reached with a credential; `send` adds `--resume <session>` | `vibe -p --output streaming --workdir <directory> --auto-approve`: every tool call runs without asking |
| Muse Code | `muse exec --json --prompt-file /dev/stdin --session-id <session> --approval-judge off --disable-reminders --no-foreign-personal-context -c hooks={} --approval-mode never --disable-write --disable-shell`, the prompt as an anonymous file on standard input (Muse reads no pipe): no writes, no shell, nothing asked; hooks off, a private configuration home without MCP servers (Muse would withhold them in the untrusted workspace anyway), the workspace never trusted, no approval judge or reminder agents; on macOS also `--disable-sandbox`, since Muse's shell sandbox cannot start inside neosian's policy; neosian names the session, and `send` repeats `--session-id` | the same without `--disable-write --disable-shell`: Muse writes and runs commands without asking |
| Pi | `pi -p --mode json --offline --agent-dir <agent directory> --session-dir <the child's session directory> --no-approve --no-extensions --no-mcp --no-skills --no-prompt-templates --no-themes --no-context-files --tools read,grep,find,ls`: no project files, extensions, skills, prompt templates, themes or context files, no MCP server at all (neosian's included), and Pi's built-in read, grep, find and ls only; a new session is named with `--session-id`, and `send` opens the session's exact file with `--session` | the same with `--tools read,bash,edit,write` |

Under a portable profile the profile fixes the mounts, so a read-only child's
neosian cannot be started with them read-only; Claude Code then allows only
neosian's tools that cannot change state (`list_skills`, `load_skill`,
`recall_turn`, `search_history`, `docs`, `memory_history`, `search_memory`,
`upkeep_review`, `knowledge`, `changes`), and Codex enables only those.

What each does not guarantee:

| harness and mode | not guaranteed |
|---|---|
| Claude Code `read-only` | Your own user settings still apply: your hooks run, and plugins you installed load. |
| Claude Code `write` | The directory's own `.claude` settings, hooks and `.mcp.json` servers load and run, and its allow rules apply. Commands that your allow rules cover run anywhere they reach. MCP tools of your other servers that your settings allow run. |
| Codex, either mode | The sandbox covers the commands the model runs, not MCP tool calls. Codex refuses an MCP tool call that needs approval when approval is `never` (observed, neosian's tools included), so a read-only child in practice uses no MCP tool; a tool your Codex configuration approves in advance runs. A project you marked trusted in Codex loads its own configuration and hooks; an untrusted one's are ignored. `approval_policy = "never"` is always passed: without it, `codex exec -s read-only` wrote a file in our test. Network follows your configuration. Codex takes a field of an MCP entry only for that entry's transport (codex-cli 0.169.0: "env is not supported for streamable_http"), so neosian reads each of `neosian-memory`, `neosian` and `neosian-cloud` with `codex mcp get` and passes only what its transport takes: a stdio entry gets the child marker in `env` and `harness` in `disabled_tools` (and, read-only, this executable and read-only arguments when it is `neosian-memory` or `neosian`); an HTTP (`streamable_http`) entry gets `harness` in `disabled_tools` in `write` and `enabled=false` in `read-only`, so a read-only Codex child whose only neosian entry is over HTTP has no neosian tools. An entry with another transport refuses the child by name, in either mode; another server with one refuses `read-only`. Codex accepting `enabled=false` on an HTTP entry was observed; accepting `disabled_tools` there has not been observed with a real Codex yet. |
| Codex `read-only` | Codex's own built-in tools stay: web search, image generation and spawning Codex's own sub-agents were among a read-only child's tools in our test. neosian does not switch them off and has not checked what each can reach. |
| Codex `write` | Your configured MCP servers and apps stay on. The child is not given `--skip-git-repo-check`, so Codex refuses a directory that is not a Git repository (read-only skips that check). |
| OpenCode, either mode | OpenCode has no sandbox for shell commands, so neither mode allows the shell, and no MCP tool runs: an OpenCode child has no neosian tools at all. Your own OpenCode configuration and plugins load, and OpenCode still starts the MCP servers your configuration registers (observed: your own neosian server, on your store with its usual access), although the preset denies all their tools. OpenCode also lists its own `skill` tool to the child: OpenCode appends its browser rule for `skill` after every agent's rules, so no agent can hide that tool, but the preset refuses every call of it (read from OpenCode 2.3.2's agent listing and code, not observed in a run). |
| Cursor, either mode | Seen live (Cursor 2026.11.22-e9042b2): with every integration file unreadable, read-only and write turns and a resumed chat completed; `--mode ask` refused the write by itself; planted project MCP and hook files never ran. Cursor also starts a local worker for the directory, whose socket a child may make (`worker.sock` in Cursor's worker directory); a worker of your own for the same directory that is already running refuses the child (its socket answers); one you start during a child's turn can still answer the child, and it can open files through its language servers outside the policy. Its worker log, transcripts, `cli-config.json`, caches and skill and plugin indexes are not kept for a child's turn (refused; the turn goes on). Your Cursor sign-in, model and `cli-config.json` permissions apply. `--force` also approves every MCP server Cursor finds; with every MCP file unreadable it finds none. |
| Cursor `write` | `--force` runs any command Cursor's permissions do not deny, outside the directory too, under the policy. |
| Mistral Vibe, either mode | In `read-only` the write tools stay visible to the model and each call is denied (observed live: `write_file`, `bash`, `edit`, `process.start`); reads outside the directory are asked and so denied. Your Vibe settings, model and key file do not apply: the child's Vibe home is private. Vibe has no sandbox of its own. Off macOS nothing but Vibe's policy bounds the child. |
| Mistral Vibe `write` | `--auto-approve` runs any command, outside the directory too, under the policy on macOS. |
| Muse Code, either mode | The arguments of Muse's tool calls are not on its standard output, so a Muse child's record holds each call's name and result but not its arguments. Your Muse model choice applies; your hooks, MCP servers and other settings do not. Its bundled plugins stay. Off macOS Muse's own sandbox bounds its shell, and `read-only` is Muse's `--disable-write --disable-shell`. |
| Muse Code `write` | Its shell runs any command, outside the directory too, under the policy on macOS (seen live: a shell command wrote in the directory). |
| Pi, either mode | Pi has no sandbox of its own and asks for no approval. `read` reaches any file you can read, outside the directory too. Pi's own session file is written in either mode. Your Pi sign-in, model and provider settings in its agent directory apply. Off macOS nothing else bounds the child: `read-only` is Pi's built-in tool list, not a filesystem boundary. |
| Pi `write` | `bash` runs any command, outside the directory too; off macOS no filesystem policy bounds it. |
| OpenCode `write` | OpenCode's permission rules match letter case exactly and macOS file systems do not, so a child refused `.opencode/plugin/x.js` can write `.OPENCODE/plugin/x.js`; it is not loaded in the child's own session, but a later OpenCode session in that directory may load it. A child can also write through a symbolic link inside the directory that points outside it: OpenCode checks the path, not where it leads. |

Your client's approval of the `harness` tool is the gate. A child can do what
its mode allows whatever the calling agent's own permissions are, so a
read-only parent that starts a `write` child can change files through it.

## Reading the child and the parent link

Each turn runs under a watcher, a neosian process outside the child. The
watcher reads the harness's own headless output as it relays it and, when
the harness completes the turn, records it through `neosian record`, as the
child's hooks would have: the prompt, each completed tool call with its input
and result, then the answer. It hands each of them over through an entry of
its own (the hidden `neosian harness-file`), which checks the watcher's plan
again and takes the session and the project from it; whatever reaches
`neosian record` itself, for any client, goes through that client's ordinary
hook readers (Antigravity's and Vibe's read their own files, Antigravity
being a client that hooks into neosian, never a child), so no payload
sent to it is taken for a watcher's. So the turn follows the recorder's rules
exactly: capture consent and capture off, `neosian record pause`, the keep
limit, and the store and policy the turn was closed under, through the same
queue and lander as any hook's turn. The recorder writes to the store this
MCP server reads, with the child's directory as its project.

What it records is what the child's own hooks would have recorded, read from
the output the harness printed, never from the shortened output the tool
returns to you: Claude Code's prompt, each tool call that succeeded with its
structured result, and its final answer; Codex's prompt, each completed
command, file change, MCP call and web search, and its last message;
OpenCode's prompt, each completed or refused tool call, and the text of its
last step; Pi's prompt, each tool call with its result, an error result
included (as Pi's own recording extension keeps it), and the text of its
last assistant message; Cursor's prompt, each completed tool call with its
arguments and result (an MCP call named `mcp__<server>__<tool>`), and the
text of its `result`; Vibe's prompt, each settled tool call with its input
and output (a denied one included), and its last assistant message. A Vibe turn is complete only when the stream ends cleanly with a
committed, completed assistant message of its session and turn and Vibe
exits 0 (Vibe prints no result, and commits assistant messages mid-turn
too): its output must reach its end, not the watcher's half-second wait
after Vibe exits, and a line that is not JSON leaves the turn incomplete;
Muse Code's prompt, each tool
result with the tool's name (not its arguments), and the `text` of its
`run.terminal.completed`, which with exit 0 alone completes a Muse turn
(`run.terminal.failed`, another session ID or no terminal event does not).
A Muse turn is the run its session linked (`session.run.linked`): a tool
result or terminal event of another run, or on another stream, is not this
turn's.
A Cursor turn is complete only with a `result` that
says `success` under the chat its first event named, after every tool call
it started completed. A Pi turn is complete only when Pi settles it
(`agent_settled`, not aborted) after every retry it began has ended, with
exit 0 and a last assistant message that stopped with `stop`: a message cut
at the model's output limit (`length`) leaves the turn incomplete, and a
stream that never settles is not recorded. Only a turn the harness reports
completed is recorded: a turn
that failed, was stopped, timed out or passed its limit is not recorded, and
a note says so. A turn is recorded whole or not at all: one line of the
harness's output past 8 MiB, or one turn's tool calls and answer past
64 MiB, records nothing for that turn, and a note says so. Everything the
watcher holds of the turn counts toward that bound (its tool calls, the
words it keeps for the answer, the inputs of tool calls whose results have
not arrived, and the call IDs it keeps to check a Pi or Cursor stream), and
a turn with more than 256 calls waiting at once for their results is not
recorded rather than recorded with one missing. Once the bound is passed it lets go of all of it and
reads no more of the turn, while the output still reaches you. While the turn
runs, the watcher keeps its tool calls in a temporary file that has no name
in any directory, which goes with the watcher.

When the child's turn is recorded in the store this MCP server reads,
`record` names the conversation and the turns that landed:

```json
{"record": {"conversation": "5eab6b3f-d0af-49c3-9c0c-a9b47c2c8ebe", "turns": "2"}}
```

Read a turn with `recall_turn(n, conversation="...")`. The conversation is
the harness's session ID (under a portable profile, the ID the profile
derives from it). Only the store says a turn is recorded. When it is not
there yet, a note says why: it waits in the record queue for its destination
(a later call confirms it), capture is off for the profile, recording is
paused for the conversation, the profile's policy keeps none of it, the
harness did not complete it, or it passed the watcher's bound. The answer is
in the tool's own output either way.

A turn is recorded once. The child's own neosian hooks spool nothing for the
session its watcher records: in a child, the record verb answers
`watched` for that session (the session `NEOSIAN_HARNESS_SESSION` names, or
any session in a Codex or OpenCode child's first turn, whose session is not
known before it starts, so another session started inside that first turn
is not recorded either). A hook that knows nothing of this, such as one of a
release before 3.0.0 or one whose harness clears its environment, may still
land a new session's first turn itself; the watcher then finds the turn in
the store and does not record it again. It does not find a continued
session's turn that way, so hooks from an older neosian beside this one can
record a continued turn twice. The watcher records a turn only under the
session it started or continued: when a harness announces a session that
already existed in this store, the tool says so, records nothing into it and
neither describes it as this child's record nor links it. Such a child is
never continued: `send` refuses, whether the server or the watcher saw it
first, so no follow-up turn reaches that conversation. A Pi or Cursor child's
session is continued only after its own watcher filed a turn of it: when
its first turn was not recorded, `send` refuses.

With `session`, the watcher records the turn with `- parent: <your ID>` in
its sessions document. Where that document lacks the line, the server writes
it itself into a sessions document in a scope it mounts read-write, but only
one that did not exist when the child's session was announced and whose
agent is the child's harness. A note says "Linked" only once the line has
been read back; a line the server just wrote is confirmed at the next call.
A child started in another project's directory is recorded under that
project and is not linked by the server, with a note saying why.

The watcher's record and the parent link were verified with stand-in
harnesses that print what the real ones printed, by reading the store. They
have not yet been checked with the real harnesses.

## Children never get the tool

A child cannot start children of its own by accident. Every layer the
harnesses support is used:

- Every child carries `NEOSIAN_HARNESS_CHILD` in its environment; a neosian
  server that sees the variable, whatever its value, omits the tool, and
  `start` refuses.
- Claude Code: `--disallowedTools mcp__neosian-memory__harness
  mcp__neosian__harness` removes the tool under either server name.
- Codex passes its MCP servers only a fixed set of variables, so the child's
  `TMPDIR` is a private directory holding a marker file the server checks.
  For `neosian-memory`, `neosian` and `neosian-cloud`, whichever `codex mcp
  get` finds, the child also gets that entry's `disabled_tools` with
  `harness` added and, when the entry is stdio, its `env` member; so does
  every other stdio entry `codex mcp list` shows running neosian, whatever
  its name (switched off in `read-only`); the `harness` tool is never served
  over HTTP. Under a profile a read-only entry's own `enabled_tools` are
  narrowed to the tools that cannot change state, never widened. On macOS every child's `TMPDIR` is that private
  directory, and the common policy refuses removing the marker.
- OpenCode: both preset agents deny `neosian-memory_harness` and
  `neosian_harness`.
- Pi: `--no-mcp` and `--no-extensions`, so a Pi child has no MCP tool at
  all and runs no neosian hook.
- Cursor: no MCP, hook or plugin file can be read, so a Cursor child loads
  none and has no MCP tool at all.
- Antigravity: the policy blocks its MCP, hook and plugin files. neosian
  records the completed turn directly from the headless stream.
- Mistral Vibe: a private Vibe home with no hooks and no server but
  neosian's own, whose environment carries the child marker; the project's
  `.vibe` is never trusted.
- Muse Code: `-c hooks={}`, a private configuration home without MCP
  servers, and an untrusted workspace (its `.muse` hooks and `.mcp.json`
  are listed but inactive).

## Bounds and ending

`start` and `send` return after starting the turn, waiting at most 3 seconds
for a new session's ID. Before a Claude Code, Codex, Cursor, Antigravity or
Muse Code turn, and a Pi turn given a `model`, the sign-in check takes 5
seconds at most. Before a Codex turn, neosian checks Codex's
configuration with three `codex mcp get` calls and `codex mcp list` (and one
more `get` for each other stdio entry that runs neosian), 5 seconds each at
most, and the turn's watcher repeats them before it starts Codex. The same
client executable serves the sign-in check, these commands and the turn: the
watcher refuses a turn when its own lookup finds another file, and on macOS
an executable that lies where the child may write refuses the child. `wait` waits at most 30 seconds. `stop` returns
within about 15 seconds. A turn past `turn_seconds` is stopped and reported
as `timed_out`. A stop that reaches the watcher after the harness completed
its turn but before the watcher began to record it prevents the record, and
the answer says so; once recording has begun, the stop does not cut it.
What the answer says about the record comes from the watcher's receipt and
the store: a turn with capture off is never said to be recorded. No answer
waits more than 3 seconds for the store; when another process holds its
lock, the answer says the record could not be checked.

Ending a turn is best effort. Whether it is stopped, passes its limit, or the
MCP server exits for any reason, including being killed, neosian walks the
harness's process tree while the harness is still running, sends SIGTERM to
each descendant and its process group (Codex starts each command in a group
of its own), then to the harness, and after 5 seconds sends SIGKILL to what
is still the same process (same process ID and start time) or appeared
since. When a turn ends normally its answer is there at once; processes left
in the harness's process group get 20 seconds and are then ended, sooner if
the child is stopped or the server exits. The watcher records the turn
before the answer arrives; a turn too large to land at once is left to the
recorder's detached lander, which no ending reaches.
If the turn's watcher process is killed, the server ends its process group
itself. A process that detached from the harness's process group before a
walk, or after the harness exited normally, can escape.

Each answer returns at most 16 KiB of new text (the newest; the bytes left
out are stated in `events`), at most 32 events (the entries that state a cut
included), the first 16 KiB of the
answer (with its full size) and 4 KiB of an error; `list` shows no text,
512 bytes of an error, and stays under 64 KiB as sent, leaving out the
oldest children past that. A turn keeps the first 64 KiB and the last 192 KiB of
its text and its last 256 events. The prompt reaches the child on standard
input, never on a command line or in a file, and is at most 256 KiB.
Commands run from an argument vector, never through a shell, and the harness
is found only on absolute `PATH` entries. A read-only child's neosian server
is started with this server's store flags on its command line, so a server
whose store URL carries user information (`https://user:secret@host`) starts
no child: the watcher refuses the turn.

## Environment and versions

The child inherits the environment the MCP server was started with, plus
`NEOSIAN_HARNESS_CHILD`, `PWD` set to its directory (OpenCode takes its
project from it), and the variables above; on macOS also the policy's
`TMPDIR`, without the store credentials, in either mode. Codex starts MCP servers with a
short list of variables, so children of a Codex session see only those (no
`CODEX_HOME` and no API keys from your shell).

Observed on 2026-11-21 with Claude Code 2.1.330, codex-cli 0.169.0 and
OpenCode 2.3.2. Pi's form is from Pi 1.7.0's installed documentation and
source, and ran live as a child of this build on macOS 27.2.1 with a local
model through an OpenAI-compatible provider (2026-11-29: a 2B Qwen behind
llama.cpp; a read-only start and a `send` that answered from the first
turn, a write start whose `write` outside the directory was refused while
its `bash` wrote in the directory; a turn the small model never finished
was not recorded). Hosted providers, and a sign-in Pi refreshes, remain
unverified. Cursor's form is from Cursor CLI 2026.09.10-fd3934a's installed
code, and Cursor 2026.11.22-e9042b2 ran live as a child of this build on
macOS (2026-11-29: a read-only start that could not write and a resumed
`send`, a write start whose file tool and shell wrote in the directory;
every turn recorded and linked; planted project MCP and hook files never
ran). Mistral Vibe 3.1.5 was measured live on 2026-11-29 and ran as a
child of this build on macOS 27.2.1 (a read-only start, a `send`, a write
start). That run showed: the turn was recorded and the parent linked, and
`send` continued the same session from the first turn's words; in
`read-only` the child could not create a file (Vibe's policy refused it);
in `write` it created one file in the directory and nothing in your own
Vibe configuration changed; sentinel hooks and MCP servers planted in the
directory's `.vibe` did not run. Muse Code 1.4.25 was measured live
the same day and ran as a child of this build on macOS (four real turns: a
read-only start, a `send`, a write start that used Muse's file tool and one
that ran a shell command). That run showed: every turn recorded and linked;
`send` continued the chosen session; `read-only` could not write; `write`
wrote with the file tool and with the shell, inside the directory, so the
shell works under the policy with Muse's own sandbox off; Muse's log showed
the planted `.muse` hooks inactive with none runnable, the planted
`.mcp.json` server never started, and your own Muse configuration did not
change; no prompt file was left behind. OpenCode's default model may bill credits you do not have;
pass `model` (a free model OpenCode lists works). Other versions may print
other events or refuse an option; the turn then fails and the error is
reported.

What this release's child handling was checked with: the filesystem policy
against the real macOS kernel (macOS 27.2.1, and GitHub's macOS 15 runner in
CI), the watcher's record, the parent link, the sign-in check and the Codex
transports with stand-in harnesses that print what the versions above
printed, and Vibe, Muse Code, Cursor and Pi with stand-ins that replay
their live lines. The real Claude Code, Codex and OpenCode have not run as
children of this release yet; the real Vibe, Muse Code, Cursor and Pi
have, in both modes, on macOS only.
