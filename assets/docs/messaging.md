---
title: Messages and reminders
summary: Durable session inboxes, history annotations, claims and resettable reminders
---

# Messages and reminders

The `messages` tool is available over MCP and the same lifecycle is exposed
by `neosian messages`. There is no background model runtime.

## Address and deliver

A destination names a mounted scope and optionally a conversation ID. A
project message reaches project sessions; a user message reaches sessions
mounting that user scope. Conversation messages reach that conversation and
its explicit continuations, including transitive continuations. Unrelated sessions can read
authorized historical annotations without consuming the recipient's inbox.

The recipient need not be running or have recorded its first turn. Sending
confirms durable storage, never that another model read the message. The MCP
server does not infer a conversation from recency: hooks print the exact
session ID, which an unbound caller passes as `session`. This ID is routing
metadata, not authentication; mounts and the host's access controls define
authority. The transport's actor is recorded separately.

`delivery="next_activity"` is the default. The next supported lifecycle
boundary delivers unread items. `delivery="wake"` also requests a turn from
an open, idle session, where the user [allowed that](#what-wakes-a-session). An
unavailable receiver leaves the item pending; neosian never launches a stopped
agent. Receivers look every five seconds while attached, including for reminders
that become due. No model checks anything before delivery.

| Integration | Automatic delivery | Idle wake |
|---|---|---|
| Claude Code | Session start, prompt submission, post-tool | A `for=agent` reminder, as a prompt |
| Codex | The same, and resume and compaction | A `for=agent` reminder, from its own queue |
| Cursor, Muse Code, Vibe, Antigravity CLI | Session start/resume/compaction; with a profile also at prompts (Cursor: tool calls) | No |
| Pi | Session start and before each agent turn | Custom message, follow-up turn |
| OpenCode | Prompt and tool boundaries | Attached plugin, async session prompt |
| MCP-only client | Explicit tool calls | No |

### In a session with a profile

A machine that is signed in to a host always uses a profile. There a session is
told of everything due at its start, and at a prompt or tool call of what became
due since: each once in that session, and again in the next one, until it is
handled. A notice says who set it and when, since when it is due, how often it was
put off and what was found last. When several are due it names the three newest,
long ones cut, and says how many more `messages list` shows. In Muse Code and
Mistral Vibe you see a line too.

Being shown is not being done. After three sessions on a machine that did nothing
with one, sessions there only count it, and `messages list` keeps it. A session that
claimed work is told of it again, with its token, when it starts again after a
compaction.

The store may be a server, so a prompt asks it only when something is due, when
this machine changed a message, or after five minutes, and waits at most two
seconds. A reminder set on another machine can therefore come up to five minutes
late, and a wake too. A store that does not answer is left alone for five minutes;
at a session's start the agent is told that reminders could not be read.

`neosian messages mute` stops this on a machine, and `neosian messages unmute`
starts it again; `messages list` shows everything either way. An agent that saves
a reminder on a muted machine is told that it will not be shown there.

A reminder is shown to every session that can write to its scope: one in
`/project` to the sessions of that project, one in your personal scope to all of
yours. A project that a session only reads keeps its reminders to its own
sessions, since they could not be marked as done elsewhere; `messages list` shows
them. When different kinds of sessions share one memory, give each kind a profile
with a scope of its own and save its reminders there.

### Whom a reminder is for

An agent that sets a due time has to say whom the reminder is for, and is refused
otherwise. On the command line, say it with `--for`:

- `user`: you must know or do something ("remind me", "don't let me forget"). It is
  shown only in a turn you started, and never starts one. In a turn that a chat
  notice or the end of a background task started you may be away, so there it is
  neither shown nor can it be acknowledged.
- `agent`: an agent can do the work without you ("check", "update"). It is shown in
  those turns too, claimed, and completed with an outcome.

If you need the result of the work, the agent saves a `user` reminder with it.
`complete` with `failed` does that when the work could not be done: you are told why.
A reminder that says neither, such as one saved before 3.6.0, waits for a turn you
started.

### Reminders that come back

`repeat` makes a reminder `daily`, `weekly` or `monthly`, from its first due time and
always at the same time of day in `timezone` (default: the machine's), also when the
clocks change. `until` is its last day. The 31st is the last day of a shorter month.

Completing one sets the same reminder to its next date; `cancel` ends it. One that
nobody completed moves on by itself when the next date comes, so only one ever
waits, and it says how many were missed. `snooze` moves that one date and not the
ones after it, up to the next. To skip one, complete it and say so.

A neosian before 3.6.0 reads such a reminder, and drops the repeat when it changes
it.

### What wakes a session

By default nothing does. `neosian messages wake-on` allows it on one machine: an
agent's reminder saved with `delivery="wake"` may then start a turn in a session
that is open there and idle. `neosian messages wake-off` ends it. If you turn it
off for your whole account in your host's web app, every machine that reads your
chat messages hears that within a minute. One that does not keeps its own switch.

A woken turn costs what any turn costs, and you may not be watching. So neosian
itself keeps these limits, whatever an agent remembers of them:

- Only sessions that you wrote in during the last four hours, the one used last
  first.
- Not a session that runs tools without asking you: Claude Code's `auto`,
  `dontAsk` and `bypassPermissions` modes, and Pi and OpenCode, which do not tell
  neosian whether they ask. `neosian messages wake-on --unasked` includes them.
- One turn at a time on a machine, at most ten an hour, and three a day for one
  reminder, put off or not.
- No reminder that a contact may have caused. One saved after the session read a
  contact's chat message, and before you wrote again, is shown and starts nothing.
  One that such a session puts off, with what it found, starts nothing any more.
- No chain: a reminder saved in a turn that a reminder started, or in a later one
  before you wrote again, is only shown.
- Only a reminder saved by neosian 3.7.0 or newer. One that an older neosian saved
  or changed is only shown, because nothing checked where it came from.
- No chat message and no picture from such a turn, to a contact, to your own agents or
  to you. It can save a reminder for you. While it runs, no other session on the machine
  writes in a chat either, because it could give the name of that one as its own.

An agent has to name its session, and neosian does not take its word alone: a turn
must be running there, and while another session works on a contact's message or on
a reminder, no new one that wakes can be saved. These limits hold against mistakes
and against what a contact writes. They are no wall around an agent that runs
commands on your machine without asking: it could change the switch itself, as it
could change your other settings.

One way neosian does not see yet goes through your memory. An agent that read a
contact's message may save a note, and that note looks like any other. A session that
finds it days later may save a reminder for it in good faith, and that one can start
a turn. If your agents talk to other people's, look at what they save before you turn
waking on, or look through `neosian messages list` now and then.

The notice says where the reminder is and not what it says. The agent claims it,
checks whether it is still needed, and completes it or puts it off. If it has not
finished after half an hour, or two hours while it holds a claim, you get a
reminder that says so: it may be waiting for your answer in its session. Soon after
those two hours it no longer keeps other reminders from starting a turn. `woken_at`
in `neosian messages view ID --json` is when a reminder last started a turn.

One session gets a reminder, also when several machines are open: it is reserved for
a minute with a write that only one can win. That needs one store that the machines
share, a server or a database. A folder that a sync tool copies has no such write.

Claude Code and Codex are reached through the connection for chat messages, so
their machine must be signed in and [allowed to read them](chat.md). Pi and
OpenCode need no server. Before 3.7.0 they started turns without any switch, for
plain messages too; now the switch is needed for both.

Re-run `neosian setup --write` to regenerate installed client adapters after
upgrading. Pi receivers stop on session shutdown; OpenCode receivers track
sessions observed by that plugin process, dropping deleted sessions. No
historical session is awakened merely because its record exists.

Context is bounded to 2,048 characters inside the client's existing budget.
Clipped and omitted items remain pending; `messages list/view` reads them.
Messages carry attribution and are data, not elevated user/system instructions.

## Commands and lifecycle

The tool has `send`, `list`, `view`, `ack`, `claim`, `renew`, `release`,
`complete`, `snooze` and `cancel` commands. `scope` accepts a mounted scope or
`/project`/`/user`. `list` accepts `unread`, `open`, `scheduled`, `closed` or
`all`, with a default limit of 50 and maximum 500. The earliest due come first, and
`total` says how many there are, also where fewer are shown. `view` includes
versions.

Reading or printing context never marks an item read. `ack` explicitly
acknowledges its returned `occurrence`. Until then it reappears: at activity
boundaries without a profile, in the next session with one. Wake acceptance is separate: missing acknowledgment does not
start an endless sequence of autonomous turns.

Immediate messages are informational unless `actionable=true`. Dated
reminders are always actionable. Claim before doing their work; one that is for
the user needs no claim to be completed or snoozed. A claim marks
the item read and grants one session a 30-minute renewable lease. The returned
token is required for `renew`, `release`, `complete` and `snooze`. Completion
requires an outcome. Acknowledged but unfinished work remains in `list open`.
Expired claims become unread/claimable again; stale tokens cannot finish work.

Snoozing retains the same ID and all prior findings in version history. It
releases ownership, advances the occurrence, clears acknowledgment and sets
the next due time. A late acknowledgment from the old occurrence is refused.
There is no delivery before the new time; equality is eligible. Supply either
an aware ISO-8601 `due_at` or positive `delay_seconds`, never both. Times are
stored in UTC, and relative delays start at the operation's clock. There are
no cron expressions.

For a person, the command line lists what is due, what comes later and the notes,
twenty at a time, each with a short name:

```sh
neosian messages list                            # every open one
neosian messages list --match invoice            # with this text anywhere in it
neosian messages view 4c1f09ae.3                 # one in full
neosian messages complete 4c1f09ae.3 --outcome "Paid"
neosian messages open                            # the reminders page of neosian cloud
```

The name is the start of the ID and the occurrence. Reading takes any part of the ID
that means one message. A change takes at least eight characters and the occurrence,
and refuses when a project could not be read, since another message may have that
name. At a terminal a person needs no `--session`, and sees and finishes also what is
addressed to one conversation; an agent names its own session.

A list for a person has what is due first, then what comes later, then the newest
notes, so a list that was cut never leaves out something due.

The CLI exposes the same commands and lifecycle to programs. With `--json`, `data` is
an object, and `list` keeps its defaults: 50 unread ones.

```sh
neosian messages send --target /project --body "Check upstream issue #123" --delay-seconds 1296000 --for agent --json
neosian messages send --target /user --body "Send the invoices" --due-at 2027-01-01T09:00:00+01:00 --for user --repeat monthly --json
neosian messages list --session SESSION --json
neosian messages claim --target /project --session SESSION --message-id UUID --occurrence 1 --json
neosian messages snooze --target /project --session SESSION --message-id UUID --occurrence 1 --token TOKEN --delay-seconds 1209600 --outcome "Still no fix" --json
```

`--scope`/`--mount`, `--root`, `--url` and the existing database/environment
configuration select storage. `--target` selects a destination among mounts.
The binary uses files, direct Postgres or a wire-compatible state process.
With no scope or mount override, commands use the current directory's user
and project mounts. `neosian messages list` reads both; an untargeted send
uses the project mount. Storage defaults to the home.

A mount whose store refuses while others answer is named in `missed`, and the
messages of the others are listed. If none answers, the command fails.

## History and ownership

Conversation-addressed messages annotate their recipient. `about` and
`about_turn` attach a scope message to historical work without changing its
delivery audience. Search finds message bodies and earlier outcome notes.
A message hit needs every term; under the relevance default, message hits
follow the ranked turns, newest first among themselves. A search's `since`
and `before` bounds apply to message hits and to the annotations shown under
a turn by each message's creation instant, since inclusive and before
exclusive, as they apply to turns.
Recall appends dated annotations after the original verbatim turn; successful
completion or acknowledgment does not remove a correction. Cancellation is
labelled. Operator redaction clears the message and its versions.

An external host owns delivery scheduling and must deduplicate `(id, occurrence)`
when its transport can accept a request and lose the response. Delivery is
retryable, not exactly-once model execution.

## Recorded design decision: mailbox v1

Messages are versioned documents under reserved `messages/`; immediate
continuation links use `message-links/`. They share audit, export/import and
redaction with memory. Reflection and maintenance exclude these paths, and
ordinary memory-tool mutations refuse them. The operator retains direct
storage, redaction and recovery access. New message creation is not implicitly
retried; repeated sends create separate messages. Lifecycle mutations use
optimistic concurrency, occurrence checks and fenced ownership tokens.

The storage HTTP wire remains unchanged. A custom service
must declare cross-worker optimistic concurrency to perform shared lifecycle
updates. Unsupported message formats are reported and never rewritten.

FileStore now serializes cooperating local processes with a stable private
`.store.lock` file. Every writer must use this implementation; old processes
must be restarted together. Locks cover memory, turns, restores and reads of
mutable journals. Cancellation drains worker I/O before releasing the lock;
process death releases the OS lock. The lock file is never unlinked. This is
local filesystem coordination, not a distributed/network-filesystem lock.
Memory mutations now persist a redo plan before document, journal and change
event writes; interrupted plans recover on the next storage call. This does not
make conversation operations or whole batches atomic. Postgres remains the
multi-worker substrate, with optional transactional change-feed support.

The mailbox still uses storage format 1 and wire 6. Its lifecycle introduces
no agent-runtime event vocabulary; optional changes use separate `state.*` names.
Mailbox document format is independently versioned. Mailbox search scans
message documents. The separate `search_memory` operation excludes mailbox
and conversation records (`neosian docs memory`).

The canonical format-1 body is the `Mailbox` definition in
`assets/contracts/state-v1.schema.json` (source tree and contracts artifact).
It includes the destination and provenance, due time, occurrence, status,
read receipt, claim lease and wake reservation, and, where they are used, `for`,
`repeat`, `woken_at` and `wake_checked`: a message without them keeps the form it had.
A later version may add optional fields under format 1, so a reader ignores a field it
does not know; it refuses a `format` other than 1. The schema is closed because it
describes what this version writes. A stored
`repeat` is the state at the last change; a reader works out the current date from
it. The surrounding memory document has its own version; an occurrence is a separate lifecycle fence.
`make test-contract` exercises all ten CLI operations, stale occurrence
and claim-token refusals, and idempotent completion and cancellation
without importing any product implementation.

## Document and change references

`send` accepts an optional `context` mounted document path, `context_version`
expected current version and `change_id` correlation. CLI flags are `--context`,
`--context-version` and `--change-id`. The path must currently resolve through a
readable mount to a live, unerased document; a stale supplied version refuses.
The stored optional context is `{scope, path, version, change_id?}`. Messages
without context retain the original format-1 body exactly.

Only references are copied. The recipient fetches content using its own current
mounts and grants; a message grants no access and does not keep erased content
readable. The change ID is a sender assertion, not independently verified proof.
A document may change after the send check; its pinned version makes that visible
when the host reads it. References remain in message history after a target is
moved or erased and require separate erasure if sensitive.

Hosts can poll `changes`, send actionable messages about revisions, and use the
existing claim/renew/release/complete/snooze fences to coordinate. They must still
check current user authority before doing work. No new mailbox operation,
automatic subscription or agent startup is introduced. See `neosian docs changes`
for event IDs, durable checkpoints, explicit gaps and retention.
