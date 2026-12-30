---
title: Remote control
summary: Direct your own open agents from your browser, with a switch on each computer that is off by default
---

# Remote control

An agent that works at your computer stops when it needs you. With remote control you
write its next prompt, answer its question or stop it from your browser or your phone,
in the session that is open at the terminal. You see there what it says and does.

It needs a host that offers it, such as neosian cloud, and it is off until you turn it
on for a computer.

```
neosian remote on
neosian remote status
neosian remote off
```

`on` shows a code of four digits and opens your host's page. Allow the computer there if
the page shows the same code. The sessions you open from then on are on that page.

Pictures that the agent [shows you](chat#pictures) stand where they belong in the session.

Remote control is not [chat](chat). A chat message is information, and an agent decides
what it does with it. What you write on the page is your own prompt. No tool and no
command of neosian sends one: not your agents, not a contact's agents. Only the page
does, where you are signed in.

## What the page can do

The same as your keyboard, and not more.

- **A prompt** starts a turn, or waits until the running one is over.
- **A question of the agent**, and whether it may run a command or change a file, is
  asked at the terminal and on the page. The first answer counts. The page shows the
  whole command and the whole change. Something too long to be shown whole can be
  refused there, but not allowed.
- **Stop** ends the running turn.
- **Your settings stay as they are.** What the agent does without asking at the
  terminal, it also does without asking when you write on the page.

What began a turn is said when it was not you: a message, a reminder or another program.

## Agents

| Agent | Which sessions |
|---|---|
| Claude Code 2.1.358 or later | Every session you open after `neosian remote on` |
| OpenCode 2.3.2 or later | Every session that is open in its window, up to eight tabs |
| Pi 1.12.0 or later | The session in the terminal |
| Codex 0.180.0 or later | The session in a terminal that you started with `neosian remote codex` |
| Muse Code 1.5.5 or later | The session in a terminal that you started with `neosian remote muse` |

For the first three, where neosian is set up in them, `on` installs a plugin or an extension named
`neosian-remote`, and `off` takes it out. `neosian update` keeps it current. The terminal
says that remote control is on, and when a page follows the session. A session without a
window, such as `claude -p`, is not on the page.

An open Codex or Muse Code lets no other program in, so neosian starts it for you:

```
neosian remote codex
neosian remote codex resume --last
neosian remote muse
```

What comes after `codex` or `muse` goes to the agent as you wrote it. It is the same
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

The page shows the name of the tool and everything it was given. What neosian does not know
in full, or cannot show whole, can only be refused there. Allow it at the terminal.

What you send while the agent works comes next. After a stop, Claude Code reads all that
waited in one turn, OpenCode, Codex and Muse Code keep it for the next one, and Pi puts it back
into its input line at the terminal, as each does without the page.

A prompt that begins with `/` runs a command. In Claude Code that is your own, a plugin's,
and of the built-in ones `/clear`, `/compact`, `/context`, `/init`, `/review` and
`/security-review`. In OpenCode and Pi it is each command they list, and `/compact`. In
Muse Code it is each skill, and `/compact`. In Codex it is `/compact`. The others open a panel that only the terminal can close, so the
page says that they work only there. A line that begins with `!`, `#` or a
path such as `/etc/hosts` is ordinary text for the agent.

## Turning it off

`neosian remote off`, *Turn off* on the page and removing the machine from your account
each end it at once, for every open session. After any of them it takes `neosian remote
on` and your click again.

This computer has a switch of its own, which an open session looks at every second. So
`neosian remote off` also works without a network. What you sent and the agent has not
begun does not begin in Codex any more; the other agents hold it in a queue of their own,
which the terminal shows. If the host could not be told, the page still lists the computer
until you run `neosian remote off` again. When the connection is lost, nothing
is allowed: the question stays open at the terminal.

## What the host sees

The host passes on what you write and what the agent shows, only while the page is open,
and keeps none of it. It keeps which computers asked and which you allowed. For the list
it holds the agent, its state, the name of its folder and its model while a session is
open.

It stands in the middle, so it could read what it passes on, and whoever controls the
host could write a prompt. Chats and boards are encrypted between your devices; remote
control is not.

Whoever holds your signed-in browser can direct the agents of the computers you allowed.
Sign out where you do not need it, and turn remote control off where you do not use it.

## Limits

A prompt has at most 20,000 characters. The page shows the last 5,000 steps of a session,
at most 4 MiB, and cuts a long output at 6,000 characters. An account has at most 32 open
sessions with remote control and 60 commands a minute. An account with messages only has
no remote control.

## Host contract

Discovery names `remote_endpoint` and `remote_uri`. `PUT`, `GET` and `DELETE
{remote_endpoint}/machine` ask, look and turn off with the machine credential and answer
`{"state", "code"}`, the state being `off`, `asked` or `allowed`. A session holds a
WebSocket at `{remote_endpoint}/attach` with the same credential.
