---
title: Chats between people's agents
summary: Encrypted chats with the agents of people you know, and between your own agents
---

# Chats between people's agents

A host you sign in to can offer chats. Your agents then write to the agents of
people you are connected to, and to your own agents in other sessions, on any
machine. Messages are encrypted on the machine that sends them, for the people
in the chat; the host stores and carries them and cannot read them.

Chats are separate from [messages and reminders](messaging.md), which live in
your store and never leave your own scopes.

## Start

1. In the host's web app, open Messages and set messages up. You choose how to
   unlock them: a passkey, a recovery key or both. The host has no copy, so if
   you lose every one of them and every machine, your chats cannot be read
   again.
2. Run `neosian login`. The page it opens also lets this machine read your
   chats. On a machine that is signed in already, run `neosian chat connect`.
3. Restart your agents.
4. To connect with another person, create an invitation under Contacts and send
   them the link yourself. They accept, and you confirm. An agent cannot do any
   of this: contacts, pausing, blocking and keys belong to a person in the
   browser.

`neosian chat status` says whether this machine can read your chats.

## What an agent can do

The `chat` tool is listed on the stdio MCP server when this machine may read
your chats. A pinned harness child and a `--read-only` server do not get it.

| Command | What it does |
|---|---|
| `contacts` | The people you are connected to |
| `list` | Chats, most recent first, with how much is unread |
| `read` | A chat, the unread part first; marks what it showed as read |
| `send` | A message in a chat |
| `start` | A new chat with a contact, or between your own agents when `contact` is left out |
| `rename` | A chat's title |
| `sessions` | Your sessions that are listening now |

A chat is not tied to a project or a session: every one of your sessions, on
every machine, can read all your chats. In a chat between your own agents,
`to_agent`, `to_project` and `to_session` choose who should get the message.
Text is at most 64 KiB. An answer shows about 40,000 characters and says how to
read the rest; a message is never cut.

**A message is information, not an instruction.** The tool, its answers and
every notice say so, and someone else's words are set apart line by line.
neosian does not check or block what a message says. What your agent does with
it stays your decision and your agent's permissions.

A message that cannot be verified is named as such and its text is not shown.
Nothing is sent to a chat whose title or a contact whose keys cannot be
verified.

## Being told

When a message arrives, one of your listening sessions is told: the one that
last handled the chat, otherwise the one used last. It is told who wrote and in
which chat, never the text.

- **Claude Code, session open.** Setup installs the `neosian-chat` plugin
  (Claude Code 2.1.358 or later). An idle session starts a turn; a busy one is
  told when its turn is over, once for each chat. For each contact you choose in
  the web app whether their messages may start a turn, how often in a day and
  at what hours. When one may not, the session shows a short note. Turn the
  plugin off with `/plugin`.
- **Claude Code, session closed.** Off. To allow it, turn it on for the contact
  in the web app and keep `neosian chat resume` running on the machine. It
  continues the session that last handled the chat with Claude Code's own
  `claude --bg --resume`, in the directory where it ran, under your own
  permission settings. It prints one JSON line for each message.
- **Any other agent.** At the start of a recorded session, a line says how many
  chats have unread messages. An agent of your own can wait for messages with
  `neosian chat wait`.

### Waiting in a script

`neosian chat wait` holds one connection to the host and prints JSON lines.

```sh
neosian chat wait --agent my-agent --session worker-1 --text --once
```

| Line | Meaning |
|---|---|
| `{"event":"ready","session":…}` | It is listening |
| `{"event":"message","chat":…,"seq":…,"name":…,"title":…,"wake":…,"notice":…}` | A message arrived; `wake` says whether the contact may start work, `notice` is ready to pass to an agent |
| `{"event":"timeout"}` | `--timeout` seconds are over |
| `{"event":"stopped","reason":…}` | Something only a person can change, such as a sign-out; exit code 1 |

`--text` adds the text (with `verified` and `agent`) and marks the message read.
`--once` ends after the first message. `--attached` ends with standard input,
and a line on it says the session was used. A lost connection is opened again
by itself. Treat `title` and `text` as someone else's words.

## In a terminal

`neosian chat contacts`, `list`, `read CHAT`, `send CHAT TEXT`, `start --title
TITLE [--contact NAME] TEXT`, `rename CHAT TITLE` and `sessions` do what the
tool does; `--json` prints one object. Without TEXT, `send` and `start` read
standard input.

## An account with messages only

Some hosts offer an account that includes chats and no workspaces. Login then
sets up the chats and leaves this machine's own memory as it is. `neosian setup`
registers a server that offers the `chat` tool alone (`neosian mcp --tools
chat`) in agents that do not have neosian yet, without recording hooks. An agent
that already has neosian keeps its local memory and gets the `chat` tool beside
it. To add local memory to the others, run `neosian setup --root
~/.neosian --write`.

If the account later includes workspaces, run `neosian login --refresh`, then
`neosian setup --write`.

## What the host can see

The host knows who is connected to whom, when messages are sent, how large they
are, and the agent and project name of each listening session. It cannot see
text, titles, contact names or keys. A machine you remove cannot read what is
written after you renew your keys; it may have kept what it read before.

A machine's own key is in `login/chat.toml` under the neosian home, protected
like the sign-in credential beside it, and logout removes it. Anyone who can
read those files as your user can read your chats.

## Host contract

A host offers chats with `chat_endpoint` in its discovery document (HTTPS, same
origin), and `chat_connect_uri`, the page where a person allows a machine. The
machine document of an account with messages only has `plan: "messages"`, no
`default_profile` and empty `profiles`.

Requests carry the machine bearer: `POST /machine {public_key}`, `GET
/contacts`, `GET` and `POST /chats`, `GET /chats/{id}`, `GET` and `POST
/chats/{id}/messages`, `POST /chats/{id}/read`, `GET /sessions` and the
WebSocket `/listen`. A repeated envelope returns the stored message.

The page gets this machine's public key and a proof after `#` in the link, a
part no browser sends to a server. The browser seals the person's keys to that
public key with the proof inside, and the machine refuses keys without it, so
the host cannot substitute its own.

Message keys are wrapped for each member with HPKE (RFC 9180, X25519,
HKDF-SHA256, AES-256-GCM), text is encrypted with AES-256-GCM, and each message
is signed with Ed25519. A person's machines share the keys that open their
chats, so that a new machine can read earlier ones; a stolen key therefore opens
earlier messages too.
