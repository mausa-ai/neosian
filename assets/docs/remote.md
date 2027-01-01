---
title: Remote control
summary: Direct your own open agents from your browser, with one switch for each computer
---

# Remote control

An agent that works at your computer stops when it needs you. With remote control you
write its next prompt, answer its question or stop it from your browser or your phone,
in the session that is open at the terminal. You see there what it says and does.

It needs a host that offers it, such as cloud.neosian.com, and a passkey. `neosian login` turns
it on: the page that approves the sign-in says so, and you can switch it off there first.
Then one switch on the computer's card in *Machines* turns it on and off, and so do these:

```
neosian remote on
neosian remote off
neosian remote status
```

Both do the same, and what you did last counts. After an update from a neosian before 3.14
it is off until `neosian login` runs once more. The sessions you open from then on are on
the page.

Pictures that the agent [shows you](chat#pictures) stand where they belong in the session.

Remote control is not [chat](chat). A chat message is information, and an agent decides
what it does with it. What you write on the page is your own prompt. No tool and no
command of neosian sends one: not your agents, not a contact's agents. Only the page
does, where you are signed in.

## What the page can do

The same as your keyboard, and not more.

- **A prompt** starts a turn, or waits until the running one is over. While it waits, the page
  shows it above the field as not sent, and the agent knows nothing of it. *Send now* gives it to
  the agent in the middle of its work: it reads it after the step it is on, and nothing is
  stopped. *Take back* puts the words into the field again, so that you can change them. Each
  that waits gets a turn of its own, in the order in which you sent them. A command such as
  `/compact` runs by itself, so it always waits.
- **A question of the agent**, and whether it may run a command or change a file, is
  asked at the terminal and on the page. The first answer counts. The page shows the
  whole command and the whole change. Something too long to be shown whole can be
  refused there, but not allowed.
- **Stop** ends the running turn.
- **Your settings stay as they are.** What the agent does without asking at the
  terminal, it also does without asking when you write on the page.

What began a turn is said when it was not you: a message, a reminder or another program.

## Files

Drop a file on the conversation, paste it or choose it, and it goes to the agent with your
prompt: up to ten files of 32 MiB each, 64 MiB together. neosian writes them on that computer,
to `~/.neosian/given/`, in a folder that only your user can read, and tells the agent where
they are. Codex gets a picture itself as well. A prompt with files waits until they are there,
and what you send after it comes after it. When one does not arrive whole, nothing of the
prompt does, and the page gives it back to you.

Claude Code usually asks before it reads a file outside its project. It does not ask for the
ones you gave it with a prompt, because you gave them; to do anything else with them it asks
as always. They go after 30 days, and with `neosian logout`.

With memory on, the pictures among them stay with the conversation, encrypted, as those do that
the agent looks at. In Claude Code you also see what you attached elsewhere, at the terminal or in
Claude's own app, for as long as the session is open.

## Agents

| Agent | Which sessions |
|---|---|
| Claude Code 2.1.358 or later | Every session you open after `neosian login` |
| OpenCode 2.3.2 or later | Every session that is open in its window, up to eight tabs |
| Pi 1.12.0 or later | The session in the terminal |
| Codex 0.180.0 or later | The session in a terminal that you started with `neosian remote codex` |
| Muse Code 1.5.5 or later | The session in a terminal that you started with `neosian remote muse` |
| Vibe 3.2.10 or later | The session in a terminal that you started with `neosian remote vibe` |
| Antigravity CLI 1.6.7 or later | The session in a terminal that you started with `neosian remote agy` |

For the first three, where neosian is set up in them, `neosian login` installs a plugin or an
extension named `neosian-remote`, and so does `neosian setup` for an agent you add later.
`neosian update` keeps it current and `neosian logout` takes it out. The terminal says that
remote control is on, and when a page follows the session. A session without a window, such
as `claude -p`, is not on the page.

The others let no other program into a session that is open, so neosian starts them for you:

```
neosian remote codex
neosian remote codex resume --last
neosian remote muse
neosian remote vibe
neosian remote agy
```

What comes after the agent's name goes to the agent as you wrote it. It is the same
terminal, with your settings and your sign-in. This needs macOS or Linux. When you open
another session in the terminal with `/new` or `/resume`, the page shows that one.
Notices of [chat](chat) messages reach it as in any other terminal. What a subagent asks
is asked on the page too.

For Codex a server of its own runs beside this one terminal, reachable only by your user
on this computer, and ends with it. A *Refuse* ends Codex's turn, as *No* does at its
terminal. When Codex asks for wider permissions, a yes holds until its turn is over, because
Codex takes no shorter one. The page says so on the button. Muse Code lets neosian join the
session itself, which it still calls an experiment. A command of several steps, such as
`make && make install`, is one question on the page, and *Allow* is for all of its steps,
this once.

Pi asks nobody before it acts, so nobody is asked on the page either.

### Vibe and Antigravity

These two have no way in for another program at all. neosian starts them unchanged in your
window and does there what you would do: it puts your prompt into the empty field and presses
Enter, it presses the key of your answer, or Escape for a stop. What the agent says and does it
hears from the program's own hooks, which it brings along for this one start, and for
Antigravity from the file that it keeps of the conversation.

neosian types only into a screen that it knows, and never while you do:

- While there is a draft in the field, and for three seconds after your last key, a prompt from
  the page waits. If you begin to write at the same moment, the page gives its prompt back.
- An answer counts only while the question that the page showed is still the one on the screen.
  *Allow* is there only if that question shows the whole command, or the file it is about.
- What you send while the agent works waits until it is done. *Take back* is there, *Send now*
  is not.
- A line that begins with `!` would go to the shell there, so the page gives it back. A command
  such as `/clear` works only at the terminal.
- A question with choices of the agent's own is answered at the terminal.

After an update of Vibe or Antigravity the screen can look different. Then neosian types nothing,
and the page says that the prompt was not sent, until a newer neosian knows that screen. At the
terminal everything works as always.

The page shows the name of the tool and everything it was given. What neosian does not know
in full, or cannot show whole, can only be refused there. Allow it at the terminal.

What you send while the agent works comes next. After a stop, Claude Code reads all that
waited in one turn, OpenCode, Codex and Muse Code keep it for the next one, and Pi puts it back
into its input line at the terminal, as each does without the page.

A prompt that begins with `/` runs a command. In Claude Code that is your own, a plugin's,
and of the built-in ones `/clear`, `/compact`, `/context`, `/init`, `/review` and
`/security-review`. In OpenCode and Pi it is each command they list, and `/compact`. In
Muse Code it is each skill, and `/compact`. In Codex it is `/compact`. The others open a panel that only the terminal can close, so the
page says that they work only there. In Vibe and Antigravity all of them do. A line that begins
with `#` or a path such as `/etc/hosts` is ordinary text for the agent, and one that begins with
`!` too, but for those two.

## Your passkey

Turning it on takes your passkey: your face, your fingerprint or your screen lock. Turning
it off never does. Without a passkey there is no remote control, and the page offers to make
one.

Each phone or browser that you use asks for it once. From then on it signs what it sends, for
as long as you stay signed in there and at most 90 days. The computer checks every prompt,
every answer and every stop itself: that it comes from a browser you confirmed, for this
session, within the last five minutes and for the first time. An answer also names the
question that the page showed. So the clocks of both have to be right.

An agent has no part in this. It cannot confirm a browser, and no message or tool can.

## Turning it off

`neosian remote off`, the switch in *Machines* and *Remove this machine* each end it at once,
for every open session. The computer holds the switch itself, and an open session looks at it
every second, so `neosian remote off` also works without a network. What you sent and the
agent has not got yet goes nowhere any more, and the page says so once it is on again.

While it is off, an open session keeps its connection and says nothing but that it is off, so
that you can turn it on from your phone. When the connection is lost, nothing is allowed: the
question stays open at the terminal. After *Remove this machine* it takes `neosian login`.

To take the right to write from a phone you lost, sign it out among your signed-in browsers.

## What the host sees

The host passes on what you write and what the agent shows, only while the page is open, and
keeps none of it. It cannot read it either: your computer and your browser encrypt it for each
other, with keys that the host never had. They are the keys of your messages, so there is
nothing to set up. A file you give lies there encrypted until the computer has fetched it, for
an hour at most.

What the host can see is which agents are open on which computer, and whether each one works,
waits for you or is done. The name of the folder, the model and the line of what the agent does now
are encrypted like the rest. It keeps how the switch of each computer stands and the public half
of your key.

A browser where your messages are not open shows only what the host sees too. Your passkey
opens the rest, for 30 days. When you remove a computer, the others use new keys from then on, and
what they say is closed to the one you removed.

This needs neosian 3.20 on the computer. An older one still sends all of it readable to the host.

It cannot write a prompt, because a computer takes only what a browser of yours signed. It
could hold something back, or deliver it up to five minutes late. The page itself also comes
from the host. Whoever changed that page could misuse your next tap of the passkey. After
that, make a new passkey, remove the old one and run `neosian login` on each computer.

Whoever holds your unlocked phone or your signed-in browser can direct the agents of the
computers where it is on. Sign out where you do not need it.

## Limits

A prompt has at most 20,000 characters, and at most 20 can wait for one agent. The page shows the last 5,000 steps of a session,
at most 4 MiB, and cuts a long output at 6,000 characters. An account has at most 32 open
sessions with remote control and 60 commands a minute. An account with messages only has
no remote control.

## Host contract

Discovery names `remote_endpoint` and `remote_uri`. `PUT {remote_endpoint}/machine` says with
the machine credential how the switch stands, `{"signer", "passkey", "number", "on"}`, and
answers `{"on"}`, what the person did last. The number is a new one at every change. A
session holds a WebSocket at `{remote_endpoint}/attach` with the same credential.
