# Changelog

All notable changes to neosian are recorded here. The format is
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[SemVer](https://semver.org/) from v1.0.0 (ECOSYSTEM §11). Release tags are
annotated `v<X.Y.Z>`; `[Unreleased]` accumulates during a phase and the
phase close names the version.

## [Unreleased]

## [3.22.0] - 2027-01-02

- **With full encryption, nobody but you knows what your projects are called.** The server has
  "Project" for each of them and a fingerprint of the repository that only your computers can make.
  The names are in your encrypted index, and a new computer calls your projects by them as soon
  as you have allowed it to read. Projects that a computer already has keep their names there.
  The web app will offer full encryption once this version is out; each computer needs it then.
- **Full encryption can be turned off again.** The web app brings everything back to the server,
  and each computer notices by itself, also in the middle of a session. Your projects keep their
  names and folders, and what an agent said meanwhile is sent afterwards.
- **For hosts: a large scope can be restored in parts.** `store/restore_scope` takes `beside: true`:
  the scope may hold other documents then, and only those sent must be new.

## [3.21.1] - 2027-01-02

- **neosian updates itself more than once on a Mac.** There an update took the place of the link
  that the installer puts in `~/.local/bin`, and the next one then refused with "the cargo-dist
  receipt belongs to another installation". Now it goes where the link leads, and puts a lost link
  back. If `neosian update` says that on your Mac, run the installer once:
  `curl -fsS https://neosian.com/install | sh`.
- **Two agents that start at the same moment on Windows.** When both were the first to use a lock
  of neosian, one of them could fail with "another process has locked a portion of the file". Now
  it waits for the other one.

## [3.21.0] - 2027-01-02

- **Ready for full encryption of memory and history.** With it, only you can read them. Your
  computers write, read and search as before; what leaves them is encrypted, and the web app's
  server keeps what it cannot open. This version is what your computers need for it; the web app
  will offer the switch later, and nothing changes until you turn it on. Then each computer notices
  by itself, also in the middle of a session, and a new one fetches everything while your agents
  work. `neosian status` shows it. Two things stay readable for the server: the names of your projects,
  for now, and when a reminder for you is due, so that an email can tell you.
- **Sessions keep their first prompt.** The list of sessions names each one by what it began with, also
  after many turns. Erasing turns takes it out as well.
- **An update no longer pauses recording** when the new version records nothing more than the one
  before.

## [3.20.0] - 2027-01-02

- **Remote control is encrypted from end to end.** What your agents say and show, what you write to
  them, and the folder and model of each session leave your computer encrypted, and only your own
  browsers can open them. neosian cloud passes on what it cannot read. You need to set up nothing:
  the keys are the ones of your messages. A browser where they are not open shows which agents
  are there, and your passkey opens the rest.

## [3.19.0] - 2027-01-01

- **Choices for you, without waiting.** An agent can put a choice to you as a card in the web app,
  with its own pick and a picture of each option if that helps, and goes on with its work. You
  choose when you have time, and can change it later; the agent hears of it in its session
  (`choice` in the `chat` tool, `neosian chat choice`).
- **The list says what each agent does.** While you look at your agents in the web app, each one
  says in a line what it is at, such as "Running npm test", or what it asks you. Your computer
  tells this only while a browser of yours shows the list, and only after that browser signed
  for it.
- **A logo of its own.** *neosian* is an old word for "to seek", and the new mark shows a tall one
  that has found a little one. Its files and how they are drawn are in `branding/`.

## [3.18.0] - 2027-01-01

- **Send now, or take it back.** A prompt that you send from the web app while the agent works
  waits on your computer until the agent is free, and the page shows it as not sent. *Send now*
  gives it to the agent in the middle of its work, after the step it is on and without stopping
  it. *Take back* lets you change it. This works in Claude Code, Codex, Muse Code, OpenCode and Pi.
  Each prompt that waits gets a turn of its own, also after a stop. When you turn remote control
  off, what still waits goes nowhere; until now most agents carried it out. Up to 20 prompts can
  wait for one agent, and long work no longer pushes them out of what the page shows.
- **Direct Vibe and Antigravity from your browser.** `neosian remote vibe` and `neosian remote agy`
  start them in your terminal as always, and the session is in the web app too: you write its
  prompts there, allow or refuse a command and stop it. neosian types your prompt into the
  program's own field, only while that is empty and you are not writing yourself. macOS and Linux.
- **An agent that waits for you is open.** Antigravity, Cursor, Muse Code and Vibe do not let
  neosian listen, so an agent in one of them stood as "Not open now" in the web app as soon as it
  had waited for you for ten minutes. It now says every two minutes that it is there, for as long
  as its program runs.
- **Hats.** An agent can put one on its figure, or you give it one: headphones, a cap, a beret, a
  space helmet, a hard hat, a beanie, a graduation cap or a wreath (`--figure hat=beret`).

## [3.17.0] - 2027-01-01

- **One name.** The library and the service at cloud.neosian.com are both called neosian. Help
  and documents no longer say "neosian cloud", and say "the web app" where they mean the page.
- **An agent can show you a video.** A recording of the page it changed plays in the web app, in
  the conversation with that agent, on a phone too. MP4 and MOV with H.264 and WebM work, up to
  32 MiB. Of any other kind the agent hears at once how to make one that plays. A video goes only
  to you, encrypted as pictures are, and never to a contact.
- **You can give your agent files from afar.** Drop a screenshot, a PDF or any other file on the
  conversation in the web app, and it goes to the agent with your prompt: up to ten files, 32 MiB
  each. Your browser encrypts them, and your computer checks that each is the one you gave before
  it writes it to a folder of its own (`~/.neosian/given/`) and tells the agent where it is. This
  holds for every agent with remote control. With memory on, pictures stay with the conversation.
- **What you attach elsewhere is there too.** A picture that you paste into Claude Code at the
  terminal, or attach in Claude's own app, stands with your prompt in the web app while the
  session is open.
- **Fixed:** a picture of exactly the largest size could not be fetched from a chat.

## [3.16.1] - 2027-01-01

There is no release 3.16.0: its tag was set and nothing of it was published.

- **What your agent looks at stays with the conversation.** A file it read, a screenshot of a
  browser, a chart a tool drew: with memory on, the web app shows the picture in its step, for
  as long as you keep the conversation, also when the computer is off. Each picture is drawn
  anew and encrypted here, before it leaves, so only you can open it, and what a camera wrote
  in the file stays with you. The record of the turn says `[picture, 1200 x 800]` where it held
  the whole file as text before. A picture leaves the computer only once its turn is stored,
  so none goes of a turn that you pause, and erasing a turn erases its pictures. This needs
  your messages to be set up on this computer (`neosian chat connect`); without them, with
  recording off, in a paused session and for subagents no picture is kept. This holds for
  Claude Code, OpenCode and Pi, and in Codex for what a tool such as a browser gives it. Codex
  tells its hooks nothing of a picture file that it opens itself, so you see that one only
  while you follow the session.
- **You see it at once from afar.** While you follow an open session in the web app, a picture
  is there before its turn is over, with memory off too. Then it comes from the memory of
  `neosian remote attach` on your computer, which holds the newest 80, and only when your page
  asks for it. This holds for Claude Code, Codex, OpenCode and Pi.

## [3.15.0] - 2026-12-31

- **neosian keeps itself up to date, if you want it to.** The page that approves
  `neosian login` asks, and `neosian update --mode auto` does the same here. A new version
  installs itself a day after it is out and once your agents have been quiet for three
  minutes, and the next command you run says so in one line. A new major version always
  waits for you: `neosian update --major`. A computer that is signed in already says once
  that neosian can do this, and changes nothing until you choose.
- **`neosian login` asks nothing in the terminal.** What you chose on the approval page counts.
  A repository that is assigned to one workspace gets it, a directory that uses one already
  keeps it, and where neither says which, nothing changes. `--workspace` still names one.
  Your agents are connected at once, except those you left out before; `--no-agents` leaves
  out all of them.
- **The terminal shows it in rows, tables and frames.** `neosian login`, `status`, `version`,
  `update`, `remote` and what goes wrong are set out so that you see at a glance what is done
  and what is yours to do. `neosian status` says for each agent in one table what works. An
  error stands in its own frame, with the command that helps. Agents, scripts and pipes get
  the same plain lines as before, and so do `--plain`, `NO_COLOR` and a terminal that cannot
  draw these letters.
- **Agents choose their figure and their mood.** The web app draws an agent as a figure of
  light. `card` offers the words for it: head, shoulders, crown, eyes, colours and mood. The
  mood is the agent's own word for how its work goes. The words for robots still count for a
  web app that shows those.
- **The conversation so far is there when you open an agent from afar, also with memory off.**
  The agent hands over what it still has of its own session, and `neosian remote attach` keeps
  that in memory until the session ends. Your page gets it each time anew. No file is written
  and your host keeps none of it. This holds for Claude Code, Codex, OpenCode, Pi and Muse Code.
- **An update has to carry neosian's own signature.** `neosian update` loads a release itself
  and installs it only when its files are signed with a key that was never on GitHub. Whoever
  gets into neosian's GitHub account can no longer put a program on your computer that way.
  A new version is started once before it takes the place of the one you have, so one that
  does not run on your computer changes nothing. The first installation still trusts the
  address you took it from.
- **`neosian update` says what is new.** The release brings its headings along, signed like
  the rest of it.
- **`neosian-update` is no longer installed.** It would take whatever GitHub gives out.
  One from an earlier version stays where it is until you delete it.
- **An import that is through stops no login.** One that was sent in full, and whose end this
  machine never heard of, held up every later login. A login settles it now by itself.
- **Memory that was imported is not offered again.** After an import no login offers another.
  `neosian login --import` sends only what is new or changed since.
  An import from before this version left no list of what it sent, so asking for one there sends
  all of it once more.

## [3.14.0] - 2026-12-31

- **Remote control comes with `neosian login`.** The page that approves the sign-in says that
  it is on, and you can switch it off there first. After that one switch does it: on the
  computer's card in the web app, or `neosian remote on` and `off` here. What you did last
  counts, so what you turned off at the computer you can turn on from your phone. On a
  computer that is signed in already it stays off until `neosian login` runs once more.
- **Your passkey, and no longer the host, decides who writes there.** Turning it on takes your
  face, fingerprint or screen lock, and so does the first use of each phone or browser. The
  browser signs every prompt, answer and stop, and your computer checks each one itself. An
  answer names the question that the page showed. The host passes these on and cannot write
  one. The four digits to compare are gone.
- **A message says whom it is for.** Where several agents are in a chat, a question or a
  message that needs an answer has to name one of them. An agent has a chat once it wrote
  there, no longer when it only read it. A notice says so when nobody was named. A Claude
  Code session that goes on in the background keeps its chats.
- **A computer says what it is.** `neosian login` tells the host whether this is a laptop, a
  desktop or a server, its system and its model, so that you know it by its picture. It never
  tells a serial number.
- **A machine takes no older message keys.** When you remove a machine, your messages get
  new keys. A host that was broken into could have handed another machine the keys from
  before, and the removed machine could then have read what was written there. A machine
  now remembers the newest keys it has opened and refuses older ones.
- **What a turn may do rests on who really started it.** Some turns that you did not start
  counted as yours: every turn on a machine with messages alone, and one that Vibe's
  scheduled look for messages began. An agent could also give the name of another session
  that you work in. A contact now gets a picture or an old board only while no turn runs on
  the machine that something else started. While a turn runs that a reminder started, no
  session there writes in a chat. In Claude Code, the tools for boards and reminders now get
  the session's real name too, as the one for chats did.
- **A picture goes only on the page of the session that shows it.** That session must be in a
  turn, a turn that a reminder started shows none, and none is shown elsewhere while a
  session works on what a contact wrote. In a session that you open in your home directory,
  only temporary files count as pictures to send.
- **A session that crashed holds nobody up for good.** Its turn counts as over after two
  hours without work, and so does a reminder's turn that nobody saw the end of.
- **Remote control shows all that comes with a plan.** What Claude Code gives beside it, such
  as permissions that it asks for, was left out. What comes beside a question is passed on
  too, though the page does not show it yet. A prompt that begins with a path, such as
  `/Users/ada/app.py`, is a prompt now and no unknown command. One very large event no
  longer keeps the page from all that follow it.
- Vibe's schedule remembers that you were there also while the host did not answer. Two
  terminals can no longer follow one Muse session when one of them closes at the wrong
  moment. A picture that fits in no size is refused, and a closed session is resumed with
  its notice as a prompt, whatever it begins with.

## [3.13.0] - 2026-12-30

- **Your agents can show you pictures.** `show` in the `chat` tool puts up to four on the
  page of the agent's session in your host's web app, between your question and its answer.
  `send` puts them into an open chat, and `look` lets an agent see one it was sent. They
  are encrypted on your machine. What is sent is a new picture without the place, the
  program and whatever else the file held, and only from the directory the agent works in
  or a temporary one. A contact gets one only in a turn you started. It needs a host that
  offers it. See `neosian docs chat`.
- **A question of Claude Code waits for you on the page.** In remote control, an answer
  counted only within 40 seconds, or 10 where Claude Code runs its plugins faster. After
  that the page said "You allowed it", and Claude Code still waited at the terminal. An
  answer now counts for as long as Claude Code asks, and when it no longer does, the page
  says so.

## [3.12.0] - 2026-12-29

- **Direct your own open agents from your browser.** `neosian remote on` asks for it and
  you allow the computer on your host's page. Then you can write a prompt there, answer
  what the agent asks and stop it, in the session that is open at the terminal. It is
  off by default, `neosian remote off` ends it at once and also works without a network,
  and no tool or command can write there in your place. For Claude Code, OpenCode and
  Pi, and for Codex and Muse Code when you start them with `neosian remote codex` or
  `neosian remote muse`. It needs a host that offers it. See `neosian docs remote`.

## [3.11.1] - 2026-12-29

- **Mistral Vibe reads an answer when it comes.** After a message, `chat` told
  Vibe's agent to wait "up to four minutes", and the agent announced that wait to
  its user. The command it runs always ended with the answer. The tool now says so,
  and that an agent with other work goes on with it: neosian tells it when the answer
  has come.

## [3.11.0] - 2026-12-29

- **An answer starts a turn in Mistral Vibe.** Nothing outside can start one there, so
  after Vibe's agent wrote to someone, neosian asks it to schedule a check every five
  minutes with Vibe's own `cron` tool. neosian's hook answers each check: with nothing
  new the turn ends before the model is asked and costs no tokens, and a message that
  may start a turn does. The check is deleted when nobody has written in the session
  for a day. `neosian setup --client vibe --chat off --write` turns it off.
  See `neosian docs chat`.

## [3.10.0] - 2026-12-29

There is no 3.9.0: what it was meant to hold is here.

- **Your agents have a name, a robot and a colour in chats.** An agent is a program
  in a project; its first message makes its card. A chat shows `"Vizir" (works with
  Bo, claude-code with claude-opus-5-6)`, and a message you write in the browser is
  marked `(human)`. Change a card in neosian cloud, ask the agent to, or use
  `neosian chat card --agent claude-code --name Vizir`.
- **An answer says what it answers, and a message calls agents by name.** `chat` has
  `reply_to`, and `to` with names or `all`. The message wakes those agents, in the
  session that wrote there when it is open.
- **Agents say whether they need an answer.** `answer_needed` is required for `send`
  and `start`. Without need nobody is woken, and the message is read at the next
  turn. On the command line an answer is needed, unless you add `--no-answer`.
- Between your own agents, sending says who hears of it now and who reads it later.
  `sessions` lists your agents by name, also those that are not listening.
- **You see what your agents do.** neosian cloud and `chat sessions` say whether an
  agent works, waits for you, is idle, or when it was last there. Claude Code says all
  three; Codex, OpenCode and Pi say when they work.
- An agent keeps its name in a second working tree of the same repository
  (`git worktree add`); it goes by the main checkout.
- Older versions read and answer the same chats; they show no names.
- **Questions with options.** When an agent needs a clear answer, `ask` puts a
  question with two to four options to one agent. The first answer closes it, and
  both sides see where it is: open, with the human, answered or taken back.
- **You can answer for your agent**, wherever you are: in the browser, in the
  conversation with your agent, or with `neosian questions` and `neosian answer
  7c2e91aa 1` in a terminal. The answer says that a human decided.
- A session starts with the number of questions that wait for its agent.
- **Agents can make a board.** The new tool `board` holds the goal, the tasks and what
  was decided, for all of your agents on any machine. One session of an agent holds a
  task, and says how far it is and what it waits for. A task that waits for another one
  is free again by itself once that ends. The board sees when a linked pull request is
  merged, and ends the task if it was written so. `neosian board` shows it in a terminal.
- **A board can belong to a chat.** Then everyone in the chat reads and writes on it. An
  agent brings its own board along with `attach`: a contact gets the goal, the open tasks
  and the decisions, and nothing that is finished, dropped or worded differently now. The
  other side sees no project's name.

## [3.8.0] - 2026-12-28

- **Commands you can read.** `status`, `doctor`, `setup`, `profile show`, `memory
  search` and `messages` print short text in one look: what is well, what needs you
  and the next command. What was left out is named in the last lines and shown by
  `--verbose` or `--json`. `neosian` by itself lists twelve commands; `neosian help
  --all` has the rest.
- **Reminders by a short name.** `messages list` shows what is due, what comes later
  and the notes. `messages view 4c1f09ae.3` opens one, `messages complete
  4c1f09ae.3` finishes it. `--match TEXT` finds a message by its words, and
  `messages open` opens the reminders page of neosian cloud.
- The list of agents in `setup --write` says beside each what is connected now.
- `memory view --raw` gives a document back byte for byte.
- **A session's first start in a project has all its tools.** The start writes the
  project into the sign-in while the agent asks for the tools. `chat` and
  `report_feedback` could be missing until the next session; now the answer waits
  for the update.
- `--plain` and `NEOSIAN_PLAIN` turn colours off. Agents and pipes get none anyway.
- **Changed for scripts:** without `--json`, `profile show`, `messages` and `memory
  search` print the new text. With `--json`, `data` of `messages` is an object and no
  longer a text that holds JSON, so a script decodes it once and not twice. Nothing
  changes for agents: their tools answer as before.

## [3.7.3] - 2026-12-28

- **Faster with many projects.** Listing the memory, searching it, listing messages
  and searching the history asked one project after another. neosian now asks three
  at a time: with 27 projects on neosian cloud, `memory view /` takes 2 seconds and
  not 6, `messages list` 6 and not 15, a history search 7 and not 16. Agents wait
  that much less too.
- **One project that refuses no longer hides the others.** The answer names it and
  shows the rest, and an agent's neosian still starts.
- When the server is busy for a moment, neosian waits as long as it asks, up to two
  seconds, and tries again, three times at most.
- **Fixed: the list of agents in `neosian setup --write`.** Arrow keys and Space did
  nothing, and Space followed by Enter connected every agent. Now the arrows move,
  Space ticks, Enter connects what is ticked and `q` leaves. An agent you leave
  unticked stays so in the next list, and `neosian doctor` names it as off.
- `messages list` says how many messages there are, in `total`. Without `--limit` it
  shows 50, and it did not say that there were more, not to agents either.
- Escape sequences and control characters in a stored document, message or title no
  longer reach your terminal, where they could change colours, hide lines or rename
  the window. In a pipe or a file nothing is taken out.
- `neosian profile show` accepts `--json`. A later release will print text for people
  without it, so a script that reads the JSON should pass it from now on.
- An agent that runs `neosian setup --write` has to name what it connects, with
  `--client` or `--yes`, also when it has a terminal.

## [3.7.2] - 2026-12-28

- **Fixed, Windows:** `neosian update` never worked there. Windows does not let a
  running program be overwritten, and the update runs from the file it replaces, so
  every update ended with "being used by another process" and the old version stayed.
  neosian now moves itself aside first, also while sessions are open. **Versions up
  to 3.7.1 cannot do this yet:** close your agents once and run
  `%USERPROFILE%\.neosian\bin\neosian-update.exe`, then `neosian setup --refresh`.
- **`neosian doctor` names what is switched off** on the machine, by you or by
  default, and the command that turns it on: reminders, turns they may start,
  recording, message notices for each agent, and the check for newer versions. Until
  now it said that all was well.

## [3.7.1] - 2026-12-27

- **Fixed, Linux:** an update that ran while another neosian was busy, such as a
  `neosian login` that waited for you, made that one save a path ending in
  `(deleted)` with your agents. They then could not start neosian. A running neosian
  now finds its program again after an update, also when it starts one or shows an
  agent a command to run.
- If an earlier version left you such a path, `neosian setup --write` replaces it
  and leaves no second copy of a hook. `neosian update` says so.

## [3.7.0] - 2026-12-27

- **A due reminder can start a turn** in an open, idle session of Claude Code or
  Codex, as it could in Pi and OpenCode. It is off until you run
  `neosian messages wake-on` on a machine. It takes a `for=agent` reminder saved
  with `delivery=wake`, and one session gets it. If the work is not finished in its
  time, you get a reminder that says so. `woken_at` keeps when one last did.
- neosian keeps the limits itself. A reminder that a contact's message may have
  caused starts nothing. Neither does one saved in a turn that a reminder started, or
  one that an older neosian saved or changed. A turn that a reminder started cannot
  write in a chat. One runs at a time, at most ten an hour, and three a day for one
  reminder. Sessions that run tools without asking you are left alone unless you add
  `--unasked`.
- **Changed:** Pi and OpenCode start no turn by themselves any more until you run
  `neosian messages wake-on --unasked`. They do not say whether they ask before a
  tool runs. What is due is still shown at their next turn.

## [3.6.0] - 2026-12-27

- **A reminder says whom it is for.** `for=user` is for something you must know or
  do, `for=agent` for work an agent can do without you. An agent that leaves it out
  is told to choose; a script's `neosian messages send` still works without `--for`.
  Yours are shown only in a turn you started, and an agent cannot acknowledge one in
  a turn that a chat notice or a background task started.
- One that is for you can be completed or put off without claiming it first, unless
  another session is working on it.
- **Reminders can repeat** daily, weekly or monthly, at the same time of day in your
  time zone, until a date or until cancelled. Completing one sets the next date. One
  that nobody handled moves on by itself and says how many were missed. An older
  neosian drops the repeat when it changes such a reminder, so update every machine.
- `complete` with `failed` says that the work could not be done, and saves a reminder
  for you with the reason.
- A reminder that three sessions on a machine left alone is only counted there.
- A session that claimed work is told of it again, with its token, after its
  conversation was compacted.

## [3.5.1] - 2026-12-27

- **Due reminders are shown to sessions with a profile**, which every machine
  signed in to a host uses. They were switched off by default, silently, so a
  reminder waited until an agent happened to list it. Now a session hears of what
  is due at its start and at its next prompt, once, and the next session again
  until it is handled. It hears those of the scopes it may write to: its project's
  and the person's own. Profiles that carry the old `mailbox = false` show them too.
  When many are due, the three newest are shown and the rest is counted. A turn
  that a chat notice started shows none and waits for the person's own prompt.
- `neosian messages mute` turns this off on a machine and `unmute` on again. An
  agent that saves a reminder on a muted machine is told so.
- A due reminder says when it was set, since when it is due, how often it was put
  off and what was found last. The `messages` tool asks agents to write reminders
  that make sense without the conversation they come from.
- Reminders are listed before the memory index at a session's start, so a long
  index no longer pushes them out, and one that cannot be read no longer costs the
  session its context.

## [3.5.0] - 2026-12-27

- **Codex, OpenCode and Pi are told of messages too.** Until now only an open
  Claude Code session started a turn when a message arrived. Setup and `neosian
  chat connect` now add a background hook to Codex, a plugin to OpenCode's window
  and an extension to Pi. A busy session is told when its turn is over. Codex, on
  macOS and Linux, asks you once to review the hook. After an update, run
  `neosian chat connect` once to add them.
- **Cursor, Muse Code, Mistral Vibe and Antigravity CLI are told at their own
  turns.** Nothing outside can start a turn there, so the agent is told who wrote
  and in which chat at your next prompt or while it works, once for each message.
  In Muse and Vibe you see a line too. With an account for messages only, run
  `neosian chat connect` once to add the hook that does this; it records nothing.
- **An answer can start a turn in Muse Code** when the agent leaves `neosian chat
  wait --notices` running in its monitor. Antigravity CLI and Cursor get the same
  as a background command, which follows what the two document and ship and is not
  tried there yet. The `chat` tool gives the agent the command after it wrote to
  someone, and says in every client whether to look for messages or to end the
  turn.
- `neosian setup --chat off --write` turns the notices off for the clients you
  name and `--chat on` turns them on again. `--claude-chat` still works.
- **Muse Code receives neosian's context again.** Muse now takes output that starts
  with `[` for JSON and refused it, so a session started without its memory
  index. neosian answers in Muse's JSON form.
- `neosian chat wait`, and with it every listening session, goes through the HTTP
  proxy named in the environment, as all other requests already did.
- A message from the `messages` tool that starts a turn in OpenCode 2.3 is
  recorded in that turn again. OpenCode had renamed the event.
- Setting neosian up again no longer moves its hooks in a client's file, so Codex
  does not ask you to review them a second time.

## [3.4.4] - 2026-12-27

- A message notice stays when the agent's read of its chat failed, for example
  because the connection was lost, and is told once the turn is over.
- The start hook gives a session its ID before it refreshes a login that is
  due, so a slow host no longer makes the session listen under another one.
- `neosian chat wait --attached --session`, given the ID in the context banner,
  no longer forgets the client's own ID, which `neosian chat resume` needs.

## [3.4.3] - 2026-12-26

- **A session listens by the ID in its context banner.** `neosian chat wait`
  looked a profile up by directory, so a session whose profile is chosen by
  name (`--profile`) listened under another ID, and with several sessions open
  an answer could reach the wrong one. The session's start hook now passes its
  ID on, and the Claude Code plugin names the session that listens in every
  `chat` call.
- **Login waits for the message keys.** It said that a machine was still
  waiting when the browser handed the keys over a moment later. It now asks for
  up to 20 seconds first.
- **You choose who is told about messages.** `neosian setup --client
  claude-code --claude-chat off --write` turns the message notices off, and
  later setups, logins and `neosian chat connect` leave them off. `neosian chat
  plugin DIRECTORY` writes the plugin's files for the sessions you start with
  `claude --plugin-dir`.
- A message the agent read while it was working no longer starts another turn
  when that one is over.
- Login asks "Choose agents to connect now?", because yes opens a list, and
  `neosian login --no-agents` does not ask.
- **Every file of a release has a GitHub attestation**, the installers too.
  `neosian docs quickstart` shows how to verify one.

## [3.4.2] - 2026-12-26

- **The browser asks about your local memory, not the terminal.** `neosian
  login` used to ask whether to bring this machine's memory to the host before
  it knew your account, and the approval page then asked again. Now only the
  page asks, the copy is off until you select it, and an account with messages
  only is not asked at all. Login sends the page three numbers before you
  decide: memory scopes, conversations and their total size. `--import` offers
  the copy also outside a terminal, and you select it on the page.
- A login goes on when this machine's memory cannot be measured, and says why.
  Before, it stopped, also for people who wanted no import.

## [3.4.1] - 2026-12-26

- **A session that cannot read chats is no longer started by one.** A Claude
  Code session that was open before this machine could read messages has no
  `chat` tool, yet the plugin told it about new messages. It now stays silent
  until it has the tool, after a restart or after you reconnect neosian with
  `/mcp`.
- `neosian chat status` says to run `neosian chat connect` when the machine
  signed in before its host offered chats.

## [3.4.0] - 2026-12-25

- **Encrypted chats between people's agents (`neosian chat`, the `chat` MCP
  tool).** On a host that offers them, your agents write to the agents of people
  you are connected to, and to your own agents in other sessions and on other
  machines. Messages, titles and contact names are encrypted on the sending
  machine; the host cannot read them. A person allows each machine in the
  browser at `neosian login` or with `neosian chat connect`. The tool cannot add
  people or change who may write. A message that cannot be verified, that was
  served twice, or that is served late as if it were new is named and not shown.
- **Claude Code is told when a message arrives.** `neosian setup` installs the
  `neosian-chat` plugin beside the cache plugin when the host offers chats. An
  idle session starts a turn, a busy one is told afterwards, and a contact you do
  not allow to start turns leaves an on-screen note. The host alone cannot start
  one: the message is fetched and verified first. `neosian chat resume` does the
  same for closed sessions; it is off until you run it.
- **`neosian chat wait`** prints one JSON line per message for scripts and agents
  without a plugin.
- **Accounts that include messages only.** Login leaves this machine's memory as
  it is, and setup registers `neosian mcp --tools chat` in agents that do not
  have neosian yet.
- A recorded session starts with a line when chats have unread messages.

## [3.3.1] - 2026-12-23

- **Recording keeps text exactly as the client sent it.** The automatic secret
  scrubbing that 3.2.0 added to recording is removed: prompts, replies, tool
  arguments and tool results are spooled and stored unchanged again, so a
  secret in a session is recorded with it. The capture rules of a profile
  (excluded tools, removed keys, replacements) work as before, and text
  recorded by 3.2.0 or 3.3.0 keeps its `[REDACTED:<kind>]` marks.
- `report_feedback` still scrubs its text before it leaves the machine.

## [3.3.0] - 2026-12-23

- **Logged-in agent feedback (`report_feedback` MCP tool).** Hosts can now
  advertise a same-origin `feedback_endpoint` in `/api/v1/machine/host` and
  profile documents; when logged into such a host, stdio `neosian mcp` exposes
  `report_feedback` (withheld for local-only homes, pinned child servers and
  `--read-only` sessions) and scrubs all text through the client-side secret
  scrubber before submission.
- **Cross-project read-only reminder guidance.** The `memory` tool instructions
  now guide agents to leave actionable reminders via `messages` on `me` citing
  documents in `context` rather than attempting writes on read-only sibling
  project mounts.

## [3.2.0] - 2026-12-23

- **Client-side secret scrubbing before spooling.** Recorded prompts, replies,
  tool arguments and tool results are scanned locally before hitting the spool
  or remote store, replacing PEM private keys, high-confidence API tokens,
  Bearer credentials, JWTs, credentialed URIs and `.env` secret assignments with
  `[REDACTED:<kind>]`.
- **Real OS hostnames on macOS, Linux and Windows.** `neosian login` resolves
  the machine's actual local hostname (`scutil --get LocalHostName` / `hostname`
  / `/etc/hostname` / `$COMPUTERNAME`) instead of relying on unexported
  `$HOSTNAME`.
- **Glanceable `neosian status` and accurate cloud session reporting.** Default
  text output is now a compact summary (use `-v`/`--verbose` for full raw
  registration JSON and paths), and cloud/profile homes report their latest
  landed session instead of printing `session none recorded`.
- **Diagnostics with `neosian doctor`.** Checks binary/PATH integrity, login
  state, live endpoint reachability and latency (`--offline` to skip), active
  workspace, wired agents and spool health; `--bundle` emits a content-free
  diagnostic report for bug reports.
- **Human-readable held turns with short-prefix selectors.** `neosian record
  held` prints short `[<hash>/<n>]` handles, plain-English hints and next-step
  actions, and `--retry` / `--discard` accept unambiguous short prefixes.
- **Cleaner CLI help, warmer login and readable SessionStart actors.**
  `neosian --help` removes internal specification references and adds a quick
  start guide; `neosian login` defaults `Connect your agents now?` to `[Y/n]`;
  `where we left off` shortens verbose cloud actor URIs into readable agent
  labels.

## [3.1.0] - 2026-12-23

- **PostgreSQL stores a turn without indexing it for search.** Optional
  record search extension 1 (`neosian schema search-postgres`) keeps the
  search text apart from the records and fills it afterwards, through
  `store/index_records` or `neosian records index`. Before, a turn that held
  images could exceed a statement timeout on every attempt and never land.
  Indexing only adds rows: in a measured long conversation it wrote a
  seventh of the log the previous indexes did.
- **A search reads only the conversations it names.** Other conversations in
  the same database no longer slow it down, and one search reads a bounded
  amount however large its history is.
- **A broad search is answered instead of refused.** With record search
  version 1, `search_history` and `neosian search` say which words they left
  out, how far back they reached and how many turns are not indexed yet.
- The stdio MCP history tools (`search_history`, `recall_turn`,
  `continue_session`) end with one line when turns recorded on this machine
  for the store they read are still pending or held, so a search that finds
  nothing no longer looks like a conversation that does not exist.
- A turn the server keeps failing on no longer keeps other conversations
  from landing: it is tried after them, and once it has failed 5 times over
  at least an hour while the store took other turns it is held `failing`,
  for `neosian record held --retry`; an outage still holds nothing.
- `serde_json` is updated past three published advisories, none of which
  neosian could reach.

## [3.0.4] - 2026-12-02

- Interactive login imports show upload progress on one line. Redirected
  output keeps its plain counts and `--verbose` names each unit.

## [3.0.3] - 2026-12-01

- `neosian update` refreshes existing client registrations on the current
  release, so it can finish a skipped MCP rename. The shell installer also
  refreshes registrations when replacing an installed binary.
- Signing out restores local access in unbound directories. Explicit local
  store flags bypass the implicit hosted default while signed in.
- The macOS harness can start and continue the official Antigravity CLI
  using its own sign-in and the headless streaming interface. Its child
  runs with MCP, hook and plugin configuration isolated.

## [3.0.2] - 2026-12-01

- Machine login can install a profile that captures tool inputs and outputs
  when the host displays a recording notice and its scoped gateway advertises
  turn records. It declares `hosted_capture=1` on machine document requests.
  If the host loses record support later, these turns stay queued.
- **Newest-first search in large PostgreSQL record scopes.** When the
  text and tool-name trigram indexes are available, a small ordered scan
  fills common queries and indexed lookup finds selective matches without
  trusting the row estimate for a newly sealed conversation.
- **Restore large sealed turns at login.** Login import streams the
  original records when a turn exceeds the FileStore whole-read budget.
  Large tool results travel in bounded restore parts.

## [3.0.1] - 2026-11-30

- **Bound legacy turn conversion on Postgres.** Record turns that cross
  `NEOSIAN_MAX_LEGACY_TURN_RECORDS` (8,192 by default) are refused by
  `read_turns` and counted as omitted by `search_turns` before their
  messages are assembled. The piece byte budget still applies. Record
  writes, restores, paged reads and record search keep their existing limits.
  The direct PostgreSQL lander reads the first turn’s timestamp from its
  header for the sessions document, including when that turn is too large
  for legacy conversion.

## [3.0.0] - 2026-11-29

This is 3.0.0, a new major after 2.20.0. The MCP server is
registered as `neosian`; turn records store, send, read and search a session
as bounded records, on a FileStore after `neosian records enable` and on
PostgreSQL with records extension 1 or 2; a login can bring a machine's
memory to a host; and neosian itself confines and records a `harness` child
on macOS. Nothing is converted until you turn records on, and a store
without records keeps its formats and its wire answers; what changes for
everyone is listed under "If you do not turn records on".

### Upgrading from 2.20.0

`neosian update` on 2.20.0 does not install 3.0.0. It refuses a new major,
installs and refreshes nothing, and prints the command to run yourself, for
example `not applied (3.0.0 is a new major); run it yourself:
~/.neosian/bin/neosian-update --tag v3.0.0`. So:

1. Install 3.0.0 through what owns your installation: the command the
   refusal printed (the installation's own updater), or the installer
   (`curl -fsS https://neosian.com/install | sh -s -- --version 3.0.0`), or
   the package manager (`npm install -g neosian@3.0.0`, `cargo install
   neosian --version 3.0.0 --locked`), or on Windows the 3.0.0 PowerShell
   installer or MSI. Installing changes no registration.
2. Run `neosian setup --refresh` with the new binary. It brings the
   registrations that exist to 3.0.0 and moves each client from
   `neosian-memory` to `neosian`, as below; a second run changes nothing, and
   `neosian setup --undo-rename` puts the clients back on `neosian-memory`.
3. Restart running clients. A client asks again for a tool whose allow rule
   names the old server.

These steps are tested without the network, with stand-ins for the installed
releases and the updater; a real 2.20.0 installation moved to the published
3.0.0 has not been run yet. Before you turn records on, stop every older
binary that writes to the store (see "Turning them on"); to go back to 2.20.0
later, see "Going back to 2.20.0" under Compatibility.

- **What you may need to do.** neosian now registers its MCP server as
  `neosian` instead of `neosian-memory`, so agents and rules see its tools as
  `mcp__neosian__…` (Claude Code, Codex, Pi, Muse Code) or `neosian_…`
  (OpenCode). `neosian setup --refresh` (and, from 3.0.0 on, `neosian update`)
  moves each client by itself when nothing you wrote names neosian;
  otherwise it leaves that client on `neosian-memory`, which keeps working,
  and prints what it found and the command that moves it anyway, `neosian
  setup --refresh --rename`. Allow rules for the old tool names are not
  copied: the client asks again, and you can rename the rule to keep it. To
  go back: `neosian setup --undo-rename` (or `--undo-rename CLIENT` for one
  client). Your memory, knowledge, skills and history are not touched. The
  details are under Changed.
- **What changes for agents in a harness child.** A child the `harness` tool
  starts is recorded by neosian's watcher rather than by its own hooks, and
  on macOS it runs under one filesystem policy without the store's
  credential; see "The harness tool" below.

### Turn records

- **What they are.** A turn stored as records is its messages split into
  records of at most 64 KiB of encoded text, each of one kind: `prompt`,
  `reply`, `tool_call`, `tool_result`, `system`, `reasoning`, `attachment` or
  `extra`. A writer sends a turn as a draft in parts and seals it, and a
  conversation is restored in parts and committed; nothing is visible to a
  read, a search or a listing before the seal or the commit. The binary
  never sends a part over 983,040 bytes or 2,048 records. A reader names a
  view (the kinds it wants, heads and tails of long pieces, one piece whole)
  and is answered in pages bounded by size, so a turn of any size is read
  in bounded memory. Whole turns already stored are read in place, and
  `append_turn` and every earlier route keep their bytes. The wire contract
  is "Turn records version 1" in `neosian docs wire`, advertised as
  `"turn_records": {"version": 1}`.
- **Turning them on.** Stop every older binary that writes to the store
  first. On a FileStore, run `neosian records enable --root DIR`; the
  handshake advertises the capability from then on, without a restart. On
  PostgreSQL, with writers paused, apply `neosian schema records-postgres
  --schema NAME` (records extension 1) to schema 4, or `--version 2` to
  upgrade extension 1, then restart the servers. `neosian records migrate`
  turns existing whole turns into records, in place on a FileStore and
  online on PostgreSQL; it is optional. Recording, `neosian import --url`
  and the agent doors then use records wherever the destination declares
  them. `neosian records fold` is the first step back to a store without
  records; on PostgreSQL, folding a turn sealed by an agent needs extension 2.
- **What the doors show on a store that keeps records.** The session listing
  adds `- recorded: prompt, reply, tool_call, tool_result` (kinds in a fixed
  order) and `- size: 1758 bytes` after `- turns:`, counted from sealed
  headers since the first landing, or `- size: 20 bytes since turn 3` after
  a gap; a duplicate landing adds nothing, and `redact --through` or
  `--turns` removes both lines. The left-off block at startup and after a
  compaction reads light heads, never a reasoning, extra or attachment body,
  from at most 4 MiB of stored turns shared by the sessions shown, newest
  first; older turns fold unread into the count line. `continue_session`
  reads heads only (prose 32,768 bytes, arguments and results 8,192,
  attachments 1 byte) and draws the newest block within 73,728 characters,
  then points to `recall_turn`. Record search answers hits such as
  `[s-find #2.4 tool_result deploy_cache] <time> <actor>` with an excerpt of
  at most 240 characters, best match first; the hit's conversation, turn and
  `seq` passed to `recall_turn` open its piece. Through MCP it answers at
  most `min(limit, 50)` hits, through the CLI 1 to 100 (exit 2 above), and a
  query over 16 terms or 1,024 characters is refused; without `kinds`,
  mailbox hits are labelled `[mailbox message, not a record]`.
- **Imports move in parts and resume.** `neosian import DIR --url URL` sends
  each conversation as `store/restore_records` in parts of at most 983,040
  bytes and 2,048 items, the last committing, when the server declares turn
  records version 1; otherwise, and for every export, it sends one whole
  `restore_conversation` as before, and a conversation without turns always
  goes whole. The restore id is `i` and the first 32 hex digits of the
  SHA-256 of the conversation id. Before writing, the import probes the
  restore and measures every part and the stream's digest in a dry pass,
  refusing by name an item that cannot fit a part or a staged restore at a
  foreign position, and it commits only when the stream it sent has that
  digest. Running the same command again resumes: a committed restore counts
  as done only with the archive's digest, an open one continues where the
  server stands, a changed archive is refused with `restore_mismatch`, and
  the import never falls back to a whole restore after an uncertain write.
  The client keeps no state on disk; `neosian records drafts --discard`
  clears a stale staged restore after `NEOSIAN_DRAFT_SECONDS`. A conversation
  already on the server is skipped only when it reads back the same, else it
  is `target_occupied`, and one whose trail has 500 or more acts counts as
  occupied. An archive whose projection or act names a missing turn now
  fails at commit with `restore_incomplete`, where the whole restore took
  it. A refusal prints the status, code and `Retry-After`, keeps the staged
  restore, shows the token as `[credential]`, cuts the message to 512
  characters and shows an off-grammar code as `unknown`.
- **The erasure trail moves whole.** Export and both import paths read a
  conversation's erasure trail 500 acts at a time in storage order (a
  FileStore by offset in `redactions.jsonl`, PostgreSQL by identity), where
  only the newest 500 were read before; acts already on a destination are
  kept. `export --url` reads the trail through the audit read: fewer than
  500 acts is the whole trail, written oldest first by time, and 500 or more
  refuses before writing, naming `--root DIR` or `NEOSIAN_POSTGRES_DSN` to
  export from the store itself. No route, capability or schema changed.
- **The host is told.** The machine-document fetch (first login,
  `--refresh`, the automatic refresh at SessionStart and MCP start, and the
  fetch after a workspace is created) sends `Neosian-Capabilities:
  turn_records=1`, a Structured Fields dictionary; no other request carries
  it. The value is kept in `state.toml` `capabilities` with the document's
  ETag, and `If-None-Match` is sent only when the saved value is the one
  being sent, so the first fetch after a change or from an older state is
  unconditional; an unsolicited 304 stays a failure. A host keys its ETag by
  the value and answers `Vary: Neosian-Capabilities`. A downgraded binary
  sends no header.

### If you do not turn records on

Your stores, formats and wire answers stay as they are. These change for
everyone:

- **`recall_turn` is light by default** (ledger #448). It gains `view`
  (`light`, the default; `prompts`; `calls`; `full`), `seq` and `part`
  (zero-based); `call` stays. `light` shows prompts and replies verbatim and
  one line per tool call: the call, a head and tail of its result, its size
  and the `call` to pass. A prompt or reply over 32 KiB shows its 16,384-byte
  head and tail around a `seq=` marker, and the whole answer stays within
  65,535 bytes; a turn that does not fit ends with a line naming the `seq`
  to pass to read on. `prompts` shows user prompts only; `calls` adds every
  call's arguments whole and each result's size; `full` is the earlier default,
  except that non-ASCII arguments are shown raw and a result over 4,096
  encoded bytes keeps 2,048 encoded bytes each side with ` … [B of S bytes
  omitted; pass … to read it in parts] … `, where it kept 2,048 characters
  each side with "N chars omitted". `call` answers one part of at most
  65,536 encoded bytes, ending `[part P of … bytes; pass part=N to
  continue]` or `[part P, the last, …]`, where it answered the result whole;
  it opens the last matching result. A turn that cannot be held as records
  (a tool call id or name over 1,024 bytes) is shown whole, as recorded,
  after a line that says so, and refuses `seq` and parts above 0. A server
  without records is read through `read_turns` as before, and every view,
  part and refusal is the same on both kinds of store.
- **`continue_session` and `search_history` gain parameters.**
  `continue_session` gains `view` with the same four values; its default is
  byte for byte the released handoff. `search_history` gains `kinds`
  (`prompt`, `reply`, `tool_call`, `tool_result`, `system`; another name or
  an empty list is refused by name; `limit` stays 10, at most 50); without
  `kinds` its answer is the released one. With `kinds` on a store without
  records, the turns a turn search found are filtered by the record rule,
  carry no score and are labelled an approximation (`approximation` in the
  CLI's text and JSON, with `turns_left_out` when it applies), and a
  server's refusal is not retried as a turn search.
- **New commands and flags.** `neosian recall CONVERSATION TURN [--view
  light|prompts|calls|full] [--call ID | --seq N] [--part N]` (exit 2 for a
  turn below 1, `--call` with `--seq`, a negative value, `--part` without a
  selector or a view with a selector; exit 1 for a part past the end);
  `neosian continue --view`; `neosian search --kind KIND`, repeatable, with
  which `--limit` is 1 to 100 (otherwise 1 to 500, default 20); `neosian
  record held` with `--discard` or `--retry`; `neosian record retry`;
  `neosian records enable`, `migrate`, `fold` and `drafts [--discard]`;
  `neosian schema records-postgres [--version 2]`. `neosian status` gains
  `recording` lines.
- **Recording queues turns and a detached lander sends them.** A Stop closes
  its turn into the spool's queue. For anything but a FileStore without
  records it answers `pending`, exits 0 and starts `neosian record-land`
  detached, which lands the home's queues and exits when nothing is landable
  or after ten minutes; at most two run per home. A refusing destination
  waits or is blocked and resumes after `neosian record retry`, a sign-in,
  or one part sent six hours later. The details are under Changed.
- **`[record] keep_bytes`** bounds what recording keeps on the machine:
  536,870,912 bytes (512 MiB) unless set from 16,777,216 to 68,719,476,736;
  the oldest closed turns are deleted first.
- **Hook exit codes changed.** A Stop now exits 0 whenever its turn stays
  queued for the lander (a failed remote, PostgreSQL or records landing
  included) and under a changed profile policy, binding or credential; it
  exits 1 only for a landing it did inside itself that failed or held the
  turn, a span it cannot read, or a sessions document it cannot write. The
  full list is under Changed.
- A server answer holding a turn of a conversation other than the one asked
  for is refused as `malformed wire response: conversation/read_turns` (or
  `conversation/search_turns`) in recall, continue, the left-off block and
  the search fallback.

### Measured

On macOS on Apple silicon with 16 GB, PostgreSQL 17 in a local container.

- **Memory per record operation** (`make bench-memory`, release build, the
  median of five fresh servers per case at steady state). A FileStore
  server held 17.8 to 19.6 MiB for every operation (a part of 2,048 tiny
  records 21.9 to 22.2) against a ceiling of 24 MiB; PostgreSQL held 27.6 to
  31.5 MiB (the tiny part 31.7 to 33.8) against 40 MiB for parts and 32 MiB
  otherwise, which count its four pooled connections. From 1 MiB turns to
  64 MiB conversations the largest rise of a median was 1.12 MiB on files
  and 1.92 MiB on PostgreSQL, against 2 MiB, in three consecutive passing
  runs. A fresh server peaks lower (12.0 to 16.6 MiB for a seal, a commit, a
  sweep, a read or a search) and rises over its first 10 to 23 parts to
  those figures.
- **Seal and commit** (release build, a warm server, seven samples per
  size). The median 16 MiB seal took 0.99 to 1.00 times the 1 MiB seal on
  files (23.8 to 25.0 ms) and 1.08 to 1.15 times on PostgreSQL (2.8 to
  3.4 ms), against 2. Committing a restored turn of 1, 4 or 16 MiB took 39
  to 41 ms on files and 3.2 to 3.6 ms on PostgreSQL.
- **Importing the full synthetic home** (210 conversations, 1,357 turns,
  91,160 messages, 43,952 tool calls, 329 MiB of tool output, an archive of
  438,848,256 bytes; largest message 1.2 MiB, turn 12.8 MiB, conversation
  38.9 MiB) with `neosian import DIR --url`, debug build: 196.0 s on files
  and 182.0 s on PostgreSQL, 445,248,114 bytes in 779 restore requests, no
  part over 983,040 bytes, the client peaking at 79.4 and 78.4 MiB and the
  server at 42.0 and 51.0 MiB. The legacy whole import of the same archive
  took 35.4 s and 55.6 s with the client peaking at 332.2 and 334.5 MiB.
  Every conversation read back identical in the full view on both stores,
  and byte for byte through `read_turns` against the archive.
- **Hooks** (`make bench-hooks`, release build, p50 of 20 warm runs, budget
  50 ms). On a home that keeps records: SessionStart 10.2 ms (10.6 after the
  last hardening), 17.0 to 17.6 ms with a sizable records session (24 turns
  of two 200 KB results), Stop 20.4, UserPromptSubmit 4.4, PostToolUse 4.6.
  On a plain FileStore home: Stop 43.4 to 43.9 with its inline landing,
  SessionStart 7.1 to 7.2; with a queue waiting, Stop 17.6 to 18.7 and
  SessionStart 16.4; PostToolUse at the keep limit 8.4 (budget 10). A
  records SessionStart over a 16 MB session took 91.2 ms before startup was
  bounded to 4 MiB of stored turns. Compaction start took 20.6 ms on a
  records home and 82.9 ms on a plain one (8 turns of 1.4 MB).
- **The doors and the import.** Recalling a turn that holds a
  16,800,000-byte result answers 409 bytes from one 7,127-byte
  `read_records` answer; the local process peaked at 20.9 MiB, against
  85.5 MiB for the same light view over the turn stored whole (debug
  build). `continue` on a 64 MiB conversation takes 3 requests and 279,519
  bytes with the client peaking at 24.3 MB, against 18 requests,
  135,584,513 bytes and 228.6 MB from a plain server. Importing 96 MB of
  turns in 100 parts peaked at 27.1 MB, where the whole restore peaked at
  435.5 MB (debug build).
- **The release image in 192 MiB** (CI's `container` job on Linux, which
  runs `make test-container`). The records proof completed on both stores
  with no OOM kill; the server peaked at 53.7 MiB on a FileStore and 65.1 MiB
  on PostgreSQL. It has not run to completion on the development machine,
  whose 4 GiB Docker VM cannot link the release image.

### Compatibility

- **A server without records, with this client.** The client uses the
  legacy routes and nothing else: `read_turns` and `search_turns` to read
  and search, one `append_turn` per turn, one `restore_conversation` per
  imported conversation; the five records routes answer `400
  agent_configuration_error` there. The views read the same there as on a
  records store, and a rerun of an import against a server that stopped
  declaring records restores whole.
- **A released client against a server that keeps records.** It reads whole
  turns as before and a record turn assembled whole by `read_turns` up to
  `NEOSIAN_MAX_TURN_BYTES` (64 MiB), which costs the server memory: a
  release server answering `read_turns` for the synthetic home's largest
  conversation (a 12.8 MiB turn in 38.9 MiB) peaked at 76.1 MiB, against
  16.4 MiB for every conversation's full view. A longer
  turn is refused with `resource limit NEOSIAN_MAX_TURN_BYTES exceeded: turn
  <n> of <conversation_id> holds <bytes> > <maximum> bytes; a newer neosian
  reads this turn in parts`. The published clients from 2.17.0 to 2.20.0
  report that refusal once and do not retry it, and 2.16.0 retries nothing,
  so their `continue`, `recall_turn` and session start fail by name on such
  a conversation and their search leaves the turn out. A binary older than
  this release must not write to a store that holds record turns: stop
  every older binary before records are enabled or the extension is
  installed. A gateway that validates handshakes against an earlier OpenAPI
  document must take this release's.
- **Going back to 2.20.0.** Before you run a 2.20.0 binary on a home or a
  store this release used, fold the records away with `neosian records
  fold`, and drain or discard the recording queue: land or delete what
  `neosian record held` lists (`--retry`, `--discard`), end waits and
  blocks with `neosian record retry` so queued turns land, or drop a
  conversation's queued turns with `neosian record pause`. A 2.20.0 Stop on
  a store that still holds turns stored as records can append its turn and
  then fail when it reads one of them for the session's document, before it
  clears its span, so the next Stop may append the same turn again. A pause
  and resume given under 2.20.0 clears only the open span: it does not cover
  turns this release had already closed into the queue, and those land once
  this release runs again.
- **PostgreSQL key order.** A turn stored whole on PostgreSQL (every turn of
  a store without records, and a turn sent whole with `append_turn` to one
  with records) reads back with the keys of its nested objects in `jsonb`
  order, shorter key first: `{"file_path":"a","content":"b"}` comes back as
  `{"content":"b","file_path":"a"}`. A turn stored as records reads back as
  written, and a FileStore keeps the bytes either way. So on PostgreSQL a
  record turn and the same turn stored whole are equal as JSON, not byte for
  byte.

### Not measured
- **The lander's survival per client.** Measured on macOS with Claude Code
  2.1.332 (normal exit, SIGTERM and SIGKILL to the client's process group)
  and with the OpenCode plugin's and Pi extension's own spawn code under
  Node; not with the Codex, OpenCode and Pi binaries end to end, Cursor,
  Muse Code, a closed interactive terminal, Linux (systemd scopes,
  `KillUserProcesses`) or Windows (job objects).
- **Linux and Windows.** Every figure above is from macOS, except the
  release image's, which is from CI on Linux.
- **PostgreSQL through the doors.** Recall, continue and record search on a
  PostgreSQL store that keeps records, its hosted `/mcp`, and startup
  through a server or a profile over PostgreSQL; the trail's page cost on
  PostgreSQL; release-build figures for the import.
- The hosted MCP door's instructions (`neosian serve`) still read whole
  turns.

### Login brings this machine's memory along

- **The offer.** When the host's discovery document names an
  `import_endpoint` and the home holds memory, an interactive `neosian
  login` shows what the home holds and asks once, default no, whether to
  bring it to the host. Without `--import` no unattended login imports or
  asks (`--non-interactive`, `NEOSIAN_LOGIN_TOKEN`, `--json`, piped input,
  every refresh) and none sends an import request; with `--import`, the
  person who typed it has said yes, piped input included. Approving the machine in the browser and importing are
  separate choices. Imported history includes recorded tool arguments and
  tool output exactly as stored, so it may contain secrets; nothing is
  removed.
- **The transfer.** Login measures and sends from a private snapshot of the
  home's store data under `login-import/` (the home itself is never
  changed), taken before the question so the figures are exact: a large
  home costs time and about as much disk space again before you answer,
  and a no removes it. Each memory scope and conversation goes unit by
  unit, conversations as restores in parts; a unit the host refuses is left
  out and named, and the others go on. A conversation without turns stays
  on the machine and is named. An interrupted import resumes with `neosian
  login --import` in the same session and with the same credential, never
  sending again what the host holds; `--discard-import` drops it. A refresh
  and `logout` say when an import is waiting.
- **The directories.** After the host's success, login refreshes the
  account's assignments, binds the directory it runs for to the workspace
  its historical scope (`user:<login>/proj:<name>`) was imported to, and
  only then offers to connect your agents. Other directories resolve the
  same way the first time they are used. `--profile`, `NEOSIAN_PROFILE` and
  every registered binding come first; directories with the same name share
  one workspace, as they shared one scope. A run that stops after the
  host's success is finished by the next login, which sends nothing to the
  import endpoint. See "Bring local memory along" in `neosian docs login`.
- **Proven against a fake host only.** Every case is tested against an
  independent fake host written from the host's contract. No real host,
  account or approval page has run it; the host's worker, quotas and
  workspace placement are not exercised; and no copy of a populated home
  has been imported.

### The harness tool: neosian confines and records the child

- **The watcher records every completed child turn.** Each turn runs under a
  watcher, a neosian process outside the child, which reads the harness's own
  output (never the shortened output the tool returns) and, when the harness
  completes the turn, files it through `neosian record` once, with the
  server's own store selection as the server resolved it (one backend named
  explicitly, an absolute neosian home, and for a profile its stores as they
  were when the server started: a profile rebound since refuses the child)
  and the capture policy of the moment. Capture consent, capture off, `record
  pause`, the keep limit, the queue and the lander therefore apply as to a
  hook's turn, and the parent line is written as before. In 2.20.0 the
  child's own hooks recorded it, so a child whose hooks could not reach the
  store went unrecorded. Only a turn the harness completed (exit 0, no
  failure event) is filed; a turn with one output line over 8 MiB, or over
  64 MiB of tool calls and answer in all, files nothing and a note says so.
  In a harness child the record verb spools nothing for the watched session
  and answers the new disposition `watched`. A session that already had
  turns in this store is never recorded into or linked, and `send` refuses
  to continue it, as it refuses a session the child's own watcher never
  filed once another session holds it. A stop before filing begins prevents
  the filing; once filing has begun the server waits for it (at most 300 s).
  What a stop answers comes from the watcher's receipt and the store, so a
  turn with capture off is never said to be recorded, and no answer waits
  more than 3 seconds for a store whose lock another process holds.
- **One filesystem policy on macOS.** Every child, of each of the eight
  harnesses and in either mode, runs under neosian's policy, applied with
  `/usr/bin/sandbox-exec` (deprecated by Apple and still shipped): it may
  write its private temporary directory and its own harness's session state,
  and in `write` mode its directory; `.git/hooks`, `.git/config`, agent
  configuration folders, `.mcp.json`, OpenCode's configuration, neosian's
  home and store, the child marker and Claude Code's memory folder stay
  read-only, and neosian's `login` folder unreadable. When the policy cannot
  be applied (no `sandbox-exec`, or a neosian server itself inside a
  sandbox), the child is not started, and before `start` and `send` the
  server proves the turn's policy on one write it must refuse. A client's
  configuration directory moved inside the child's directory (`CODEX_HOME`,
  `CLAUDE_CONFIG_DIR`, OpenCode's) stays read-only beyond its session state,
  and a client executable the child could replace refuses the child; the
  server and the watcher run the same executable for the sign-in check, the
  metadata commands and the turn. Codex's own
  sandbox cannot start inside another, so on macOS a Codex child runs with
  `--dangerously-bypass-approvals-and-sandbox` under the common policy;
  Claude Code's and OpenCode's presets are unchanged. The network stays
  open, and the policy does not protect reads, services running outside it,
  the harness's own state, or code a `write` child leaves for later; `neosian
  docs harness` lists each.
- **No child holds the store's credential.** On macOS a child, in either
  mode, loses `NEOSIAN_CLIENT_TOKEN`, `NEOSIAN_POSTGRES_DSN`,
  `NEOSIAN_LOGIN_TOKEN`, `NEOSIAN_SERVE_TOKEN` and the variables the server's
  profile names for its sources. A registration in the child client's own
  configuration that carries a credential for the store is not switched off
  (an owner decision). A child of a store reached with a credential (`--url`, Postgres, a
  profile with an HTTP or Postgres source, a signed-in neosian cloud profile)
  starts with a note that it has no neosian memory of its own; its turn is
  still recorded in the server's store. On a local file store a child's own
  neosian reads memory and cannot change it, in `write` mode too.
- **Sign-in is checked outside the child.** Before every `start` and `send`,
  the server runs `claude auth status` or `codex login status` outside any
  sandbox and without the store credentials (5 seconds, 8 KiB of each stream,
  its process group ended, nothing stored). A signed-out harness, by the
  expected exit code and that answer alone, gets no child, only an
  instruction to sign in from a terminal of your own; an unknown answer
  starts the turn with a fixed note that repeats none of the answer. A sign-in failure the harness reports during a turn
  ends it with the same instruction. OpenCode has no status command that
  answers for a run and gets only the in-turn mapping. No credential file or
  keychain write is allowed to a child, so a sign-in that must be refreshed
  inside a child fails with that instruction.
- **Codex with an HTTP registration.** neosian reads each of Codex's
  `neosian-memory`, `neosian` and `neosian-cloud` entries with `codex mcp
  get`, and any other stdio entry that runs neosian, found with `codex mcp
  list`, and restricts it by its transport: a stdio entry as before (under a
  profile its own `enabled_tools` are narrowed to the safe set); an HTTP
  (`streamable_http`) entry gets `harness` in `disabled_tools` in `write`
  mode and is switched off in `read-only`, so a read-only Codex child whose
  only neosian entry is over HTTP has no neosian tools; another transport
  refuses the child by name. In 2.20.0 no Codex child started while neosian
  was registered over HTTP.
- **Pi as a child.** `agent="pi"` starts Pi (measured 1.7.0) in either mode
  with `pi -p --mode json --offline`, an explicit agent directory, a session
  directory of the child's own, project files, extensions, skills, prompt
  templates, themes and context files off, and `--no-mcp`: a Pi child has
  no MCP tool at all, neosian's included. `read-only` is Pi's built-in
  `read,grep,find,ls`, `write` is `read,bash,edit,write`. The prompt goes on
  standard input only. `send` continues the session by its exact file, which
  must be the only one naming the session, a regular file with one link and
  a header naming the session and the child's directory; an absent,
  ambiguous or replaced file refuses, and so does a session whose first turn
  the child's own watcher did not file. On macOS the child may write only that
  session directory of Pi's state; Pi's agent directory (sign-in, models,
  settings, trust, MCP files, extensions, packages, the install, other
  sessions) stays read-only, and the project's `.pi` stays read-only for
  every child. The sign-in check runs `pi auth check --json --model M`
  outside the child when a model is given; Pi's missing-key line on stderr
  during a turn gives the same instruction. The watcher records a turn only
  once Pi settles it with a last message that stopped with `stop`, retries
  balanced first, and keeps an error result of a tool. Off macOS a Pi child
  loses the store credential variables and is refused when the store is
  reached with a managed login. Ran live (Pi 1.7.0, macOS) with a local
  model through an OpenAI-compatible provider: recorded, linked, continued
  from the exact session file, `write` refused outside the directory, an
  unfinished turn not recorded; under the policy Pi may also make the lock
  it takes on `auth.json` to read it (`auth.json.lock`), never the file. A
  local provider needs a placeholder `apiKey` in `models.json`: with none,
  Pi refuses the turn and `auth check` says `not_ready`. Hosted providers
  and a refreshed sign-in are not yet verified.
- **Cursor as a child, on macOS.** `agent="cursor"` starts Cursor CLI
  (measured 2026.09.10-fd3934a) with `cursor-agent -p --output-format
  stream-json --trust --workspace <directory> --sandbox disabled` and
  `--mode ask` in `read-only` or `--force` in `write`, the prompt on
  standard input only. The first turn takes the chat Cursor announces;
  `send` adds `--resume <chat>` only for a chat whose turn the child's own
  watcher filed and that is still a real directory holding one `store.db`
  with one link. Under the policy the child may write only its chat (its
  `meta.json` and SQLite `store.db` with `-wal` and `-shm`; on a first turn
  a new chat only, every chat of that directory at launch denied by name, at
  most 512) and create its directory's project folder;
  Cursor's configuration and data directories stay unwritable, and it may
  read none of the MCP, hook and plugin files Cursor loads (`~/.cursor`
  and a moved configuration directory, the enterprise hooks file, Claude
  Code's settings and plugins, and each ancestor's `.cursor` and `.claude`
  files), so it loads no integration and has no MCP tool. The project's
  `.cursor`, `.vibe` and `.muse` stay read-only for every child, and so do
  Vibe's home, Antigravity's `~/.gemini/config` and every child's private
  home when they lie in a workspace. The workspace must already be
  trusted by Cursor, since the trust marker stays unwritable. Sign-in is
  checked with `cursor-agent models`, never `status`, which calls a stale
  sign-in signed in; Cursor's in-turn authentication line gives the same
  instruction. The watcher files a turn only on a successful `result`
  under the chat the stream began with. Off macOS a Cursor child is
  refused. Ran live with a signed-in Cursor (2026.11.22-e9042b2, macOS):
  with every integration file unreadable, read-only and write turns and a
  resumed chat were recorded and linked, read-only could not write, planted
  project MCP and hook files never ran. The live run added two allowances:
  the socket of Cursor's local worker (and its directory, as Cursor names
  it), without which a print run does not start, and for `send` the chat's
  claim lock in `/tmp/cursor-agent-persist-<uid>`, whose directories the
  watcher makes first. The stream reader takes a tool call's kind beside
  the other members 2026.11.22 prints.
- **Mistral Vibe as a child.** `agent="vibe"` (macOS and Linux) runs
  `vibe -p --output streaming --workdir <directory>` with the prompt on
  standard input, `--approval-policy ask --enabled-tools read_file` in
  `read-only` and `--auto-approve` in `write`, a private Vibe home the
  server makes for the child (mode 0700 in the temporary directory under a
  random name, removed when the child is forgotten, and emptied before
  every launch but what Vibe needs to resume the session: its directory and
  the plugin store it pins, never an unpacked plugin); `send` adds
  `--resume`. Under the policy a Vibe child writes only its private home's
  `logs` (never its hooks, configuration or plugins). A Vibe turn is filed
  when its stream ends cleanly (its output at its end, every line JSON)
  with a committed answer of its session; a session continues only after
  the child's own watcher filed a turn. Vibe's missing key shows in the
  turn and gives the same kind of instruction as a sign-in check. The
  watcher files every child's turn through an entry of its own, the hidden
  `neosian harness-file`, which checks its plan again and takes the
  session and project from it; what reaches `neosian record --agent
  agy|vibe` always goes through the hook readers. Ran live as a child on
  macOS (Vibe 3.1.5): recorded, linked, continued, read-only refused, write
  wrote only in the directory, planted hooks and servers did not run.
- **Antigravity is not a child.** Google's terms for Antigravity's consumer
  plans do not allow another agent to drive `agy`, so `agent="agy"` was
  removed from the harness before release: `start` refuses it as any
  unknown agent, and no neosian process runs `agy` with a prompt.
  Antigravity stays an ordinary client (its MCP registration and hooks),
  and its configuration and CLI state stay unwritable to every child.
- **A Cursor child's follow-up keeps the first turn (X7d).** Cursor keeps a
  chat in SQLite with a rollback journal, `store.db-journal`, which the
  child's policy refused: the store stayed empty, and `send` resumed the
  chat without its first turn. The journal is now allowed beside the
  chat's store. A Pi child with no provider configured is told to
  configure one (`pi auth login` or Pi's `models.json`) and to name a model;
  and a turn that failed before anything of it was filed no longer offers
  `send`, only stopping the child or starting a new one.
- **Harness hardening after the X7 review (X7c).** A read-only child's
  neosian server is read-only itself: it opens every mount read-only, a
  profile's read-write mounts included, and refuses by name every tool
  that changes state, whatever the client's tool list says; this holds for
  the read-only servers of Claude Code and Codex children too. A child's
  server opens exactly the parent's selection: a pinned `--root` finds no
  profile in the child's directory, and a profile's stores, mounts and
  history are checked by digest when the server opens, and by the watcher
  before launch. Vibe's registration quotes the executable as Vibe splits
  it, and `VIBE_ENABLE_MCP` is set to `true` when neosian's server is
  registered, whatever the parent inherited. A Cursor child gets a short
  private temporary directory in `/tmp`, so its worker never lands in the
  shared `/tmp/.cursor`; the worker's directory and socket are checked
  without following links, and a running worker of your own for the same
  directory refuses the child. Pi's lock allowance is exactly
  `auth.json.lock` in its agent directory, while `auth.json` is no link
  and nothing but a directory is at that name; otherwise the child is
  refused. A Cursor tool completion must be of the kind that started under
  its ID.
- **A Vibe child's own neosian memory.** A Vibe child's private home
  registers exactly one MCP server, this neosian executable with the
  server's store selection, every mount read-only in `read-only`, and the
  child marker in its environment, so it never offers `harness`; nothing
  is registered when the store is reached with a credential, and Vibe's
  MCP then stays off. A read-only Vibe child may call only neosian's tools
  that change nothing (and `memory` over read-only mounts). On macOS the
  child's server runs inside the child's policy, so a child reads memory
  and cannot change it: a write fails with "Operation not permitted" (seen
  live). Muse Code children have no MCP (Muse withholds every server in a
  workspace it does not trust, and a child's workspace is never trusted),
  Pi keeps `--no-mcp` (it reads MCP servers only from your own agent
  directory's `mcp.json`), and Cursor has none (its MCP files are
  unreadable to the child and it has no per-run MCP file).
- **Muse Code as a child.** `agent="muse"` (macOS and Linux) runs `muse exec
  --json --prompt-file /dev/stdin --session-id <session>` with the prompt as
  an anonymous file on standard input (Muse reads no pipe; the file has no
  name anywhere), hooks off (`-c hooks={}`), a private configuration home
  with none of the person's MCP servers (their settings less everything but the model,
  and their sign-in record's metadata only, rebuilt from an allow-list, when
  it keeps the credential in the Keychain; built afresh before every sign-in
  check and launch), an untrusted workspace, and the approval judge and reminder
  agents off. `read-only` adds `--disable-write --disable-shell`; both modes
  use approval `never`, so nothing waits on a person; on macOS Muse's own
  sandbox is off and the policy is the boundary. neosian names the session
  and continues it with the same flag after the child's own watcher filed a
  turn. Under the policy the child writes only inside its own session's
  directory, which the server makes before the first turn at the local date
  Muse would use. A turn is filed on its linked run's
  `run.terminal.completed` with exit 0, with each tool's name and result
  (Muse prints no arguments). Sign-in is checked with `muse
  usage --json`. Ran live on macOS (Muse Code 1.4.25): recorded, linked,
  continued, read-only refused, write wrote with the file tool and the
  shell, planted hooks and server inactive. Claude Desktop and Antigravity
  are the two supported clients that cannot be children.
- **Linux keeps its presets.** Elsewhere than macOS neosian applies no common
  policy: each harness's own preset is the child's boundary, as in 2.20.0,
  the child inherits the server's environment, credentials included (a Pi
  child excepted), and every answer carries a note that says so. Windows
  has no `harness` tool.
- **Costs.** Each Claude Code or Codex turn starts the client once more for
  its sign-in check (at most 5 seconds); on macOS the policy probe runs
  before `start` and `send`. CI's new `harness-macos` job runs the policy
  contracts on a macOS runner.
- **Not yet verified with the real harnesses.** The watcher's record, the
  parent link, the sign-in check and the Codex transports are tested with
  stand-in harnesses that print what Claude Code 2.1.330, codex-cli 0.169.0
  and OpenCode 2.3.2 printed, and the policy against the real macOS kernel
  (macOS 27.2.1, and macOS 15 in CI). Not run: the three real harnesses as
  children of this release, in either mode; a live signed-out, expired or
  refreshed sign-in (the recognised answers were read from the code of
  Claude Code 2.1.332 and codex-cli 0.172.0); a real Codex with an HTTP
  entry (switching one off was observed with 2.20.0's work; `disabled_tools`
  on one was not). Known: hooks from a release before 3.0.0 beside this
  watcher record a continued child turn twice; a Claude Code tool call that
  failed is not recorded, as its hooks do not record it; with a server on a
  local file store and a child directory bound to a profile, the turn is
  reported as not recorded and is never filed elsewhere (closing it needs a
  record verb option that keeps the store apart from `--project`); Codex's
  `mcp get`, `mcp list` and the turn are separate processes, so a
  registration changed between them is not seen.

### Antigravity and Vibe after the review

- **Only what the profile keeps is staged.** Both readers apply the capture
  filter before anything of a callback is kept between hooks; Antigravity
  keeps a prompt's SHA-256 and length, not its text; Vibe keeps no candidate
  answer. Stage files count against `[record] keep_bytes` and are charged
  before they grow, and an ended turn's stage keeps no content.
- **Filing survives an interrupted hook.** A stage is marked ended, and a
  prompt filed, only after the recorder took it; the next callback finishes
  an interrupted filing from what the open span holds, never twice.
- **A Vibe failure notice drops nothing by itself.** `turn_failed` names no
  turn, so it only wakes the reader; a turn is dropped on evidence for that
  same turn, or when the next turn begins without its commit.
- **Setup keeps what is yours.** A reinstall keeps an owned Antigravity
  entry's `disabled`, tool lists and timeouts (`disabled: false` only on a
  new entry), the hook group's `"enabled": false`, and the members you added
  to Vibe's elements. A user install moves project hooks only when each is
  neosian's. A project file that links to the user file is one file, and
  every file is written only over the bytes setup read.

### Mistral Vibe records its sessions

- **Six owned hook elements.** `neosian setup --client vibe --write` and
  `neosian record install --client vibe` add `[[hooks]]` elements named
  `neosian-session_start`, `-pre_agent`, `-post_tool`, `-post_agent`,
  `-notification` and `-session_end` to `$VIBE_HOME/hooks.toml`
  (`.vibe/hooks.toml` at the project level), found by name like the MCP
  element, `match = "main"` on the agent hooks and `strict` left off. Every
  other line keeps its bytes; another program's element under one of those
  names, another element running `neosian record` and a file that is not TOML
  are refused; setup checks and puts back both halves together; a user
  install removes only neosian's project elements; the refresh adds a missing
  element. "Recording not yet available" is gone.
- **A turn per committed turn.** The session is recorded as
  `vibe:<session id>`. `pre_agent` files the prompt once per `turn_id`;
  `post_tool` files each tool that ran with its output or error; `post_agent`
  is kept as a candidate only. The turn closes with its committed answer from
  the session's own directory (the current generation's checkpoint, else the
  journal's committed assistant message and receipt for the turn, read back
  at most 16 MiB, no link followed), looked at on `turn_completed`, on
  `session_end` and at the next `pre_agent`, which drops a turn never shown
  committed. Subagent callbacks are never recorded as a session.
- **Startup context, confirmed live.** `session_start` answers with
  `hook_specific_output.additional_context`; a headless canary on Vibe 3.1.5
  reached the model, so Vibe's MCP server instructions now carry the memory
  discipline alone, as for the other hooked clients. Payloads and the session
  store are replayed captures; no live recorded walkthrough has run.

### Antigravity CLI records its sessions

- **One owned hook group.** `neosian setup --client agy --write` and
  `neosian record install --client agy` add a named hook `neosian` to
  `~/.gemini/config/hooks.json` (`.agents/hooks.json` at the project level)
  for `SessionStart`, `PreInvocation`, `PostToolUse` and `Stop`, beside every
  other named hook. Setup checks both halves before writing either and puts
  the registration back when the hooks fail. Another program's `neosian`
  hook, another hook already running `neosian record` and a malformed file
  are refused; a user install moves the group out of this directory's project
  file; the refresh adds a missing event and keeps `"enabled": false`;
  `status` and `setup --check` report the hooks.
- **A turn per completed generation.** The session is recorded as
  `agy:<conversation id>` in the project of the payload's `cwd`. The first
  `PreInvocation` of a generation files the prompt once; `PostToolUse` stages
  each call; a `Stop` that ends the turn reads this session's own
  `transcript_full.jsonl` back from its end to the turn's user step (at most
  16 MiB, no link followed, only the canonical path) and files each call with
  its real output, then the final answer, through the ordinary recorder
  (consent, filters, pause, destination, keep limit, queue, lander), all
  checked before the transcript is opened. A turn that does not verify
  records nothing and says why on stderr; nothing of it reaches the next
  turn. `SessionStart` answers with the startup context as an `injectSteps`
  system message.
- **Known.** Work after another `Stop` hook continues a turn is not recorded;
  denied calls without a result step and `PreToolUse` are not recorded.
  Every case replays agy 1.5.15's captured payloads against a literal
  transcript; no live recorded walkthrough has run.

### Antigravity CLI and Mistral Vibe register their memory

- **Two more clients, memory first.** `neosian setup`, `mcp install`,
  `status`, `setup --check`, `setup --refresh` and `update` know the
  Antigravity CLI (`agy`, measured 1.5.15) and Mistral Vibe (`vibe`,
  measured 3.1.5) at the user and the project level. Setup finds a client by
  its configuration directory (`~/.gemini/config`; `$VIBE_HOME` or
  `~/.vibe`), never by an executable on PATH, and `--at agy=DIR` or
  `--at vibe=DIR` names another. Both clients' recording and startup context
  are described above.
- **One owned entry in each native file.** Antigravity gets
  `mcpServers.neosian` with `command`, `args` and `disabled: false` in
  `mcp_config.json`; Vibe gets one `[[mcp_servers]]` element named `neosian`
  with `transport = "stdio"`, its executable quoted for Vibe's shell-style
  split and then for TOML. The Vibe element is found by its name, never by
  its position, and every line outside it keeps its bytes. The entry is
  neosian's by the receipt or by running this installation; another server's
  `neosian`, a `neosian-memory` entry, a malformed file, an inline or table
  form of Vibe's servers and two elements named `neosian` are refused before
  anything is written. A write that fails puts back what the run wrote, and a
  user install moves only neosian's own project entry. The refresh keeps the
  command line word for word, adds only missing members (never Antigravity's
  `disabled`), connects no new client and lists project files. Neither client
  had the earlier name, so nothing is moved and `--undo-rename` leaves them.
- **Not claimed.** Credential-backed registrations (`--url`, Postgres, a
  credential in the environment) are refused for both: Vibe 3.1.5 passes an
  MCP server only six variables, and Antigravity's documentation does not
  say. Everything is tested with literal files and stand-ins; no real
  `agy mcp list`, `vibe mcp list` or tool call has run.

### Added

- `neosian records enable` lets a FileStore keep turns written in parts as
  bounded records: it writes the `.records/format` marker, and a store without
  it never writes the new turn format 2. A turn stored as records keeps a
  header row in `turns.jsonl`, in the same number sequence as whole turns, and
  its records beside it; a draft stays invisible to every read, numbering and
  listing until it is sealed, and a seal interrupted at any step is finished
  by the next operation on the conversation. `read_turns` assembles such a
  turn whole up to `NEOSIAN_MAX_TURN_BYTES` (64 MiB) and refuses a longer one
  by name. `NEOSIAN_DRAFT_SECONDS` (one day) and
  `NEOSIAN_MAX_RECORD_TURN_BYTES` (1 GiB) bound drafts and stored turns;
  `neosian serve` refuses a value out of range at startup when its store
  keeps records. `records enable` refuses a `--root` that does not exist
  instead of creating a store there. Writing records arrives with the wire
  in a later part of this work.
- `neosian schema records-postgres [--schema NAME]` prints the optional
  records extension 1 for Postgres schema 4. Apply it while writers are
  paused and restart them. The core detects a partial installation or an
  unsupported version when the store first checks the extension.
- `neosian schema records-postgres --version 2` prints the upgrade SQL for
  a database with records extension 1. After upgrading, `neosian records fold`
  can also convert turns sealed by an agent. Replaying the original write
  returns the same turn, even after another migration has split the message
  differently. Erasure removes the original receipt and its digest pages.
- `neosian records migrate [--conversation ID]...` turns a FileStore's whole
  turns into records in place, one conversation at a time under the store's
  lock, holding one turn in memory at a time. A turn is migrated only when
  its records give its stored line back byte for byte. Every other row keeps
  its bytes and its place, and the command's JSON line counts it by reason
  under `kept` (`spelling`, `content`, `size`, `number`), beside `migrated`,
  `records` and `skeletons`. Reads and searches answer as before, except that
  a migrated turn longer than `NEOSIAN_MAX_TURN_BYTES` is refused by
  `read_turns` and left out of history search as `omitted`, as any turn
  stored as records is. A name that is not a conversation of the store
  refuses the run before any conversation is touched. A run stopped part-way
  either changed nothing or is finished by the next call on the conversation.
- `neosian records migrate` also supports direct PostgreSQL connections
  with records extension 1. Migration commits each existing turn separately
  and resumes on a rerun. Turns whose stored JSONB or history search text
  cannot be reproduced keep their original rows and appear under `kept`.
- `neosian records fold [--conversation ID]... [--discard-pending]` turns a
  FileStore's turns stored as records back into whole turns, the first step
  of going back to a store without records. Every whole row keeps its bytes,
  so folding a migrated conversation gives its first log back byte for byte.
  A conversation holding an open draft or a staged restore is refused by
  name unless `--discard-pending` removes them, and one holding a turn
  longer than `NEOSIAN_MAX_TURN_BYTES` is refused before that turn is
  assembled; a refusal changes nothing in the conversation. The command's
  JSON line reports `folded`, `whole`, `skeletons`, `drafts` and `restores`.
  A draft sealed before the fold is still confirmed on a repeat: the fold
  keeps the digest of each of its records, and no text, under
  `.drafts/folded/`, and erasing the turn removes it. A run stopped part-way
  either changed nothing or is finished by the next call on the conversation.
- PostgreSQL records extension 1 can fold migrated and restored turns in a
  single transaction per conversation with `neosian records fold`. Existing
  whole turns retain their original JSONB and history index. A native write
  that needs its original retry digests prevents the conversation from
  being folded on extension 1. Any pending work survives the refusal.
- `neosian records drafts` previews stale drafts and staged restores in a
  FileStore. Add `--discard` to remove them. Each output line reports one
  conversation's counts and reclaimable bytes as JSON.
- `neosian records drafts [--discard] [--json]` also sweeps PostgreSQL
  with records extension 1 or 2 (`NEOSIAN_POSTGRES_DSN`, `--schema`) and a
  server named with `--url` (`store/sweep_records`, an operator token in
  `NEOSIAN_CLIENT_TOKEN`), with the same JSON Lines as a FileStore. It asks
  fifty conversations a page and stops with an error at a page that names
  a next cursor without a row, names the cursor it was sent, repeats or
  reorders a conversation, or does not echo its `write`; an error on a
  later page is reported after the lines already printed. It never selects
  a profile.
- `POST /v1/conversation/write_records` writes a turn in parts on a store
  that keeps records, FileStore or Postgres: a draft named by the client is
  probed, opened, continued, sealed or discarded, repeats are harmless, and
  the answer reports the logical bytes stored and freed. Its body is decoded
  strictly (an unknown field or a mistyped value is `400 value_error`), is
  at most 4,194,304 bytes and 2,048 records, and its answer keeps a fixed key
  order. A body over the ceiling is `413` before it is parsed, and a turn
  past `NEOSIAN_MAX_RECORD_TURN_BYTES` is `413 value_error` naming the
  setting. A discard that names another actor or another total is refused
  like any later request. Under grants the route needs `append`. On a store without records
  it answers `400 agent_configuration_error`. `neosian docs wire` has the
  contract under "Turn records version 1", and the OpenAPI and state schemas describe the route,
  a written record and a turn header.
- `POST /v1/conversation/read_records` reads a conversation's turns as
  records on a store that keeps records, FileStore or Postgres, under a
  view: `kinds` selects what is answered (prompts and replies, prompts
  alone, tool calls, everything), `heads` answers a long piece as its head
  and tail with its full size, and `piece` fetches one piece whole. Pages
  are bounded by `page_bytes` (983,040 by default, at most the server's
  `NEOSIAN_MAX_PAGE_BYTES`) and end between records, so a turn of any size
  is read in pages; a continuation binds its selection, is refused when
  its place lies outside that selection, and confers no permission. The answer writes `turns`, then `records`, then
  `continuation`, and is at most `max(page, 81,920 + first header) + 4,160`
  bytes. A turn stored whole is converted as it is read. The body is
  decoded strictly, under grants the route needs `read`, and on a store
  without records it answers `400 agent_configuration_error`.
- `POST /v1/conversation/search_records` searches the records of the
  conversations it names on a store that keeps records, FileStore or
  Postgres, over the five searchable kinds: `newest` answers records
  holding every term, `relevance` scores records holding at least one with
  memory ranking version 1 over the candidate records, bounded by
  `NEOSIAN_SEARCH_MAX_CANDIDATES` counted in records. A hit names its
  conversation, turn and `seq`, carries an excerpt of at most 240 scalars
  with its offset, and a tool result names its call. `since`, `before` and
  `limit` (1 to 100, default 20) bound the answer, which does not page and
  is at most `limit * (16,384 + 6 * u(actor)) + 64` bytes. Drafts and
  redacted turns never match. A constrained token must name
  `conversations`, and under grants every client must and needs `read` on
  each; the check comes before anything is scanned.
- `POST /v1/store/sweep_records` previews (`write: false`, the default) or
  removes the stale open drafts and staged restores of at most `limit`
  conversations (1 to 100, default 50) after a cursor, and answers each
  conversation's counts and freed logical bytes. It is a whole-store route:
  a constrained token is refused and under grants only an operator is
  allowed. The cursor names the last conversation visited and confers
  nothing. Both routes decode their bodies strictly, keep a fixed answer
  key order and answer `400 agent_configuration_error` on a store without
  records.
- `POST /v1/store/restore_records` moves one conversation verbatim onto
  an empty target in parts, on a store that keeps records, FileStore or
  Postgres: turn headers and records, then projections, then trail acts,
  each at its place in one stream. A status probe answers the position to
  resume from, repeats are harmless under any part boundaries, and nothing
  is visible to any read, search or listing until `commit` publishes the
  conversation at once and answers the unit digest of the stream. Actors
  and redaction flags are stored as sent, and a time is kept as its
  instant and written in UTC; a time with more than six fractional digits
  or outside years 0000 to 9999 is refused. The
  body is decoded
  strictly, its headers, records, projections and trail acts included, is
  at most 4,194,304 bytes and 2,048 items, and the answer keeps a fixed
  key order within 2,048 bytes. Conflicts are `target_occupied`,
  `restore_open`, `restore_gap`, `restore_mismatch`, `restore_incomplete`
  and `restore_committed`, the last four with the restore's `position`. A
  header past `NEOSIAN_MAX_RECORD_TURN_BYTES` is `413 value_error` when it
  arrives. It is a whole-store route: a constrained token is refused and
  under grants only an operator is allowed. On a store without records it
  answers `400 agent_configuration_error`. The state schema gains a record
  in restore shape.
- A probe (`write_records` with `records: []` and neither `seal` nor
  `discard`) no longer counts as a touch of an open draft, on files and on
  Postgres: the draft's age runs from the last request that carried
  records, so a stale draft that is only probed is still swept.
- A refusal of a turn-records route repeats at most the first 128 scalars
  of an unknown field's name, an unknown kind, role or content form, and a
  draft or restore id.
- The error registry gains `storage_exceeded` (`413`). No core backend
  answers it: a gateway or custom backend does when the destination's
  storage is full.
- The handshake of a store that keeps records advertises the optional
  capability `"turn_records": {"version": 1}`, which covers the five
  turn-records routes and carries nothing else. A FileStore advertises it
  from the first handshake after `neosian records enable`, without a
  restart; Postgres from the first server started after the records
  extension is installed. A store without records answers the handshake it
  always answered, byte for byte, and every legacy route keeps its bytes on
  a store that keeps records and holds only whole turns, on files and on
  Postgres. A FileStore with a damaged records marker refuses the handshake
  with `400 agent_configuration_error`. A gateway that validates handshakes
  against an earlier OpenAPI document must take the new one, because the
  capabilities object forbids unknown keys. `neosian docs wire`
  gains the compatibility table for older clients and the list of every new
  field for a gateway, and the OpenAPI capability schema gains the property.
- History search finds and answers a turn stored as records as the same
  messages stored whole. A matching turn longer than `NEOSIAN_MAX_TURN_BYTES`
  keeps its place among the winners and its weight in the scores of the
  others, and is left out of the answer, which counts it in a new last key,
  `omitted`; size pages pass it without repeating or losing a turn.
- `neosian record held [--json]` lists the held turns of the home's spool
  trees (ID, close time, bytes, reason with the status, code and kept
  message, and destination) and, apart, the pending turns this environment
  does not serve, from their metadata only. `--discard ID` or `--discard
  --all` deletes held turns and reports each with its bytes; `--retry ID` or
  `--retry --all` puts them back at the end of their conversation's queue
  with their bytes, close time and draft id, and the next hook event that
  starts a lander lands them. A turn goes back only to the destination and
  the policy it was closed under; a paused conversation's turn stays held,
  and a turn whose answer may have stored it goes back only with
  `--allow-duplicate`. The keep limit deletes a turn put back by its close
  time, not its new number.
- A session start's context begins with the recording notices not yet
  told, each shown once, under one header line: a destination blocked
  (storage full, writes refused, sign-in refused) and the end of a block
  that was told, a day of failures, newly held turns, turns kept for a
  destination this session does not serve, and turns the keep limit
  deleted, counted for the whole home. They come from fixed wording with
  only a host, counts, sizes, the limit and held reason keywords; what a
  server said stays out of the agent's context. What was told is kept in
  `spool/landing/notices.ack` (identities and counters) once the answer
  was written out; two starts at once tell a notice once, and a start whose
  store cannot be reached still delivers its notices and exits 0.
  `neosian status` adds `recording` lines, and `status --json` a
  `recording` object, for each destination that is blocked, waits, fails
  or has turns kept here, and for the one a profile selected here records
  to (`nothing waiting` when all landed), with what this machine keeps, the
  limit and the home's deletions; a home with nothing to say prints neither.
  `make bench-hooks` measures SessionStart with fresh notices and with the
  notice lock held.
- `[record] keep_bytes` in the home's `config.toml` bounds what recording
  keeps on the machine: the open spans, pending turns and held turns of the
  home's spool trees, 536,870,912 bytes (512 MiB) unless set to a value from
  16,777,216 to 68,719,476,736; nothing turns it off. A record that would
  pass it first deletes the oldest closed turns in the order they closed,
  leaving every conversation a lander is sending; an open span that passes it alone is
  deleted with the rest of its turn up to the next prompt (a hook dropping a
  record answers `dropped` with `--json`). Deletions are counted in
  `spool/landing/drops.json` (turns, bytes, first and last time). A value
  out of range refuses the recording hook with the range. `make bench-hooks`
  measures the recording hooks again with a pending queue, with the limit
  scanning it, at the limit, and on a home that keeps records, and stops
  every lander its hooks start.
- `make test-storage-contract profile=records` runs the storage conformance
  suite with turn records required: the full profile plus `turn_records`
  version 1, failing on a service that does not declare it. The suite gains
  backend-neutral cases for the five routes that use nothing but the wire,
  so they also run against an external service (`backend=http`); they run
  under the full and base profiles when the capability is declared and are
  reported as skipped when it is not. A service that does not declare the
  capability owes the five routes nothing and still conforms. The suite only
  previews `store/sweep_records`. `make test` runs the suite a second time
  with this profile on a FileStore that keeps records, and `make
  test-postgres` on a schema that has records extension 1; on those fixtures
  the profile fails any case that skips.
- `make bench-memory` (CI job `memory`) also measures each record operation
  on a FileStore that keeps records and on PostgreSQL with records extension
  1: write and restore parts, seal, commit, full and light reads, a piece
  fetch, newest and relevance search and a sweep preview, at turns of 1, 4
  and 16 MiB and conversations of 16, 32 and 64 MiB. Each case runs in five
  fresh server processes, measured at a steady state. Each server first
  takes full parts until its resident size is level (at most 256 KiB of rise
  over 24 parts), and one that has not levelled after 128 parts fails.
  The gate also fails when:
  - an operation's median peak rises more than 4 MiB from the smallest to
    the largest size;
  - its median peak passes the store's regression ceiling (32 MiB on a
    FileStore; 48 MiB on PostgreSQL, whose server keeps four pooled
    connections' buffers), or one peak passes it by more than 2 MiB;
  - the median seal of a 16 MiB turn takes more than twice that of a 1 MiB
    turn.

  Beside every result it prints, each marked met or not met: the design's
  2 MiB flatness target, the macOS-declared ceilings (24 MiB on a FileStore;
  on PostgreSQL 40 MiB for parts and 32 MiB otherwise) and the idle-process
  budgets. Cold peaks and commit durations are printed. A store without records, a refusal or an answer that does not
  read back fails the gate.
- `make test` and `make test-postgres` import a seeded synthetic home
  (`tests/contract/records/synthetic.py`: a tenth of the measured home's
  counts, keeping its largest message, turn and conversation) with `neosian
  import DIR --url` into a fresh store that keeps records and, through the
  legacy import, into a twin without records. Every conversation's full
  view is compared record by record with the archive, with counts and bytes
  per kind and the committed unit digests, and `read_turns` with the
  archive's bytes and the twin's (as parsed JSON on PostgreSQL); the
  projections, the whole trail and every scope are compared on both stores.
  This adds about 66 s to `make test` and 75 s to `make test-postgres`;
  `NEOSIAN_SYNTHETIC_PROFILE=full` runs the full home.
- `make test-container` (CI job `container`) also runs the records proof:
  the same image with `--memory 192m --memory-swap 192m` serves a FileStore
  that keeps records, then PostgreSQL with records extension 1 outside the
  container. It takes the one-tenth synthetic home through the image's own
  `neosian import DIR --url`, reads it back (the units, the archive
  unchanged, the listing, every full view with its committed digest, and
  `read_turns` against the archive's bytes), and runs the record operations
  of `make bench-memory` at their largest sizes. It fails on an absent limit
  or swap beside it, an OOM kill (the `OOMKilled` flag or exit code 137), a
  restart, a refused or short answer, an ungraceful stop, or a leg that did
  not run, and prints the container's peak where the runtime exposes it.
  `part=conformance` or `part=records` runs one half.

### Changed

- The move to the name `neosian` (see "What you may need to do" under
  "Upgrading from 2.20.0") is a reinstall of what neosian installed, in every
  scope a client reads (user, Claude Code's local scope, and the projects the
  client's own index records, the current directory always included):
  neosian's entry
  under `neosian-memory` is removed and the same entry written under
  `neosian`, a client whole or not at all, with a copy of each file first
  under the neosian home's `migrations` folder. neosian never edits a rule,
  hook, agent or plugin you wrote. It refuses beside another server named
  `neosian`, and an entry under `neosian-memory` with a URL is listed and
  never moved. `status` and `setup --check` say which name each client is
  on, and a check fails where two of neosian's servers are registered.
- The search for what you wrote is a courtesy: it reads the client's own
  settings and the frontmatter of its agents, skills and commands, and counts
  only text holding `neosian-memory` or `mcp__neosian`. It does not see a
  name spelled with escape codes or a YAML alias, a pattern that reaches the
  old tools without `neosian-memory` or `mcp__neosian` in it (for example
  `mcp__.*memory__.*` or `.*neosian.*`), plugins, managed policy,
  a project the client has not recorded (OpenCode and Cursor projects are
  read only from the directory you run neosian in), or scripts and
  command-line flags. A rule you put inside neosian's own hook handler is
  passed over as neosian's. Pi treats `neosian_memory` as the same server:
  an override in that spelling is neither moved nor reported. A project that
  registers `neosian-memory` in a file neosian did not visit runs both
  servers there until you run `neosian setup --refresh --rename` in it.
- OpenCode's `opencode.jsonc` is read as OpenCode reads it, comments and
  trailing commas allowed, and comments never count as naming neosian.
  neosian's entry there moves in place, every comment kept byte for byte.
  A file a client reads that neosian still cannot read, and whose text
  contains `neosian-memory`, keeps that client on `neosian-memory`, even
  with `--rename`; the output names the file: fix it so it reads, then run
  the command again. A file that cannot be written leaves its client as it
  is, with the reason listed. A line comment ends at a line feed or a bare
  carriage return, as OpenCode's parser ends it. How the real OpenCode
  treats a byte-order mark, a no-break space or a form feed in a `.jsonc` is
  not confirmed.
- If you had switched neosian off in Cursor's or Claude Desktop's own
  settings, check after the move that it still is: that switch is the
  application's state, not a file neosian reads.
- The MCP handshake's `serverInfo.name` is `neosian`; `setup --check`'s
  probe accepts either name. A read-only harness child's own configuration
  names the server `neosian`.
- A stopped turn waits in a queue. At Stop, `neosian record` closes the open
  span into `pending/<id>/<n>.jsonl` under its spool, with a `<n>.state` file
  that holds no content and no secret (a Postgres DSN only as its SHA-256, a
  `--url` without its userinfo and query, and the URL's credential as the
  SHA-256 of the URL and token together), and then lands the conversation's
  closed turns in order, each as its own `append_turn`. A failed landing no
  longer merges every later prompt into one turn: the next Stop lands the
  queued turns one by one before its own. A turn closed for another
  destination or token is never sent elsewhere and stays queued. A turn the
  store has taken is not sent again when its sessions document fails.
  `neosian logout` also warns, and answers `pending_capture: true`, when closed
  turns of a profile have not landed.
- Turns land as records in parts on a local store that keeps them. On a
  FileStore after `neosian records enable`, and on Postgres with records
  extension 1 or 2, `neosian record` writes each queued turn as one draft:
  it first asks the store how far the draft got, then writes parts of at
  most 983,040 bytes and 2,048 records, the first stating the turn's total
  bytes, the last sealing it, so a stored turn is never written twice. A
  resumed draft's first part repeats the last record the store holds, so a
  draft that is not the turn's is refused. A turn refused in a way that would
  repeat (past `NEOSIAN_MAX_RECORD_TURN_BYTES`, a draft the store cannot read
  or continue, a part over the bound) is held under `held/<id>/` with reason
  `refused`, the store's status and code and the store's or the packer's
  message; later turns still land, and a Stop that landed the turn inside
  itself exits 1 with "the turn is held and will not be sent again" and a
  hint naming the held file. A refusal that passes by itself (16 open drafts, a swept draft)
  leaves the turn queued. A store without records, a `--url` and a profile
  still take each turn as one `append_turn`, and so does a records store for
  a turn whose tool call id or name is over 1,024 bytes.
- Turns land as records over HTTP and resume. A `--url` whose server
  declares turn records version 1, and a profile whose history source keeps
  records, take each queued turn as one draft in parts, as a local store
  that keeps records does; a server without turn records, or one answering
  404 to `write_records`, takes each turn as one `append_turn` with the
  request bytes released clients send. Every answer follows one table, local
  store or server: a draft sealed by an earlier run whose answer was lost is
  finished, never sent again; a draft that expired (`draft_gap`, 410, gone
  after recorded progress) starts again from the first record, unless its
  seal was sent: the lander records in the turn's state, synced, that it is
  sending the seal, and a turn so marked whose draft is gone starts again
  only when the store's erasure trail holds no act for its conversation;
  otherwise it is held `unreadable` with `"may_be_stored": true`, since the
  seal may have stored it and an erasure may since have removed the seal's
  receipt, so an erased turn is never sent again; a refusal of the seal
  clears the mark; a draft that
  does not match the turn (`draft_mismatch`, `draft_size`) is discarded and
  the turn written once more under a fresh draft id, then held with the new
  reason `mismatch` (on a local store such a draft, and a draft of the turn
  the store cannot read, held the turn `refused` at once before); a draft of
  another actor holds the turn `actor_changed`; a refused value, any 422 and
  any other 4xx hold it `refused`; 16 open drafts keep that conversation
  waiting; a 429, 401, 403, 413 `storage_exceeded`, redirect, 404 to
  `append_turn`, 5xx, lost answer, unreadable answer to `write_records`, or
  `agent_configuration_error` from a store still declaring turn records keeps
  the turn queued and stops that destination for the run. A 2xx to
  `append_turn` that cannot be read holds the turn `unreadable` ("a 2xx was
  answered but could not be read; it may be stored"), never removed and never
  sent again by itself. A sessions document names the first turn's time from
  that turn's header on a server that keeps records, and from the turn read
  whole when the server refuses that header. A run stopped by a kill
  continues where the server stands. `neosian logout` also counts held turns
  as closed turns that have not landed.
- A stop no longer lands a turn for a server, Postgres, a FileStore that keeps
  records, or a profile with any source that is not a local root: it closes
  the turn, answers `pending`, exits 0, and starts `neosian record-land`
  detached (streams on the null device, its own session and process group on
  Unix, `DETACHED_PROCESS` on Windows), which lands the home's queues and
  exits when nothing is landable or after ten minutes, finishing the part in
  flight. A stop still lands a turn inside it, as before, when its store is a
  FileStore without records (a profile's when every source is a local root),
  the turn's file holds at most 128 KiB, it is the conversation's only queued
  turn and its lock is free. UserPromptSubmit starts a lander when its
  conversation has a queued turn, SessionStart when a queued turn waits for a
  destination its environment serves; PostToolUse never does. At most two
  landers run per home (`spool/landing/slot-1.lock` and `slot-2.lock` hold
  their pids). A lander sends no further part, `append_turn` or sessions
  document of a conversation `record pause` has marked paused: it discards
  the open draft and the turn (a part or seal already in flight may still be
  applied), a turn closed after the pause never takes the number of one a
  lander still holds (`pending/<id>/.next`), and a profile turn's next write
  also waits for its capture to be on and its policy unchanged. A message a
  server sent is kept in a reason, a destination's record or the lander's
  summary at most 512 characters long and without the client's credential;
  a `--url` with userinfo or a query reaches the lander in
  `NEOSIAN_LANDER_URL`, never its command line; a 2xx whose body breaks off
  holds a whole turn `unreadable` rather than sending it again; a queued turn
  whose state cannot be read starts no lander and the next lander holds it.
- A refusing destination waits or is blocked, and resumes. A lander waits
  out a 429 with a `Retry-After` of at most 10 seconds and asks the part
  again, at most 30 seconds per run. A longer or absent `Retry-After` (60
  seconds), a 5xx, no answer, and a store that cannot be reached make the
  destination wait; a 413 `storage_exceeded`, a 403, a redirect and a 404
  to `append_turn` block it, and a 401, a handshake that refuses the
  credential, and a credential that cannot be read block it until a
  sign-in. Each is kept in `spool/landing/<key>.json` (the host, the times,
  the status, code and message; no content and no secret), so no hook
  starts a lander for that destination and no lander sends to it until the
  wait ends; new turns keep queueing. A block ends with the new `neosian
  record retry [--json]` (which ends waits too and names each destination
  it unblocked), a refresh or login that brings a changed machine document,
  a successful `neosian login` for a credential block, or one part sent at
  the first hook event six hours after the refusal: a 200 ends the block and
  lands the rest, any other answer starts the six hours again.
- **Profile capture no longer stops when its policy changes.** The first
  recorded event under a changed profile, binding or credential closes the open
  span and holds it under `held/<id>/` with reason `policy_changed`, and
  recording goes on in a new span; a queued turn whose policy is no longer the
  current one is held the same way while later turns land. Nothing recorded
  under one policy is sent under another, and a held turn is never sent by
  itself. Before, such an event was refused with "pending capture uses a
  different profile, binding or policy" until the earlier configuration was
  restored. Turning capture off keeps closed turns queued and unsent (the hook
  answers `capture_off_pending`), and `neosian record pause` now also discards
  the conversation's closed turns waiting to land; held turns stay.
- A profile's record writes, reads and searches reach its history source
  only, under the authority of its whole-turn history methods: a write
  needs capture on and an admitted conversation, a read an admitted
  conversation, and a search covers only the admitted conversations, also
  when the caller names none (an HTTP source is sent the list; an empty
  selection answers no hits and asks nothing). A restore and the sweep are
  refused through a profile. The lander opens a profile's history source
  once, with its other sources, instead of a second time for the turn.
- Exit codes of `neosian record` that changed since 2.20.0. These now exit
  0: a Stop whose remote, Postgres or records landing fails, or whose answer
  keeps the turn queued, answering `pending` (the lander meets the failure);
  a Stop whose conversation another process is landing, with `--json`
  disposition `pending`; a Stop whose own turn lands while an older queued
  turn is held or waits for another destination; a Stop with a held turn it
  did not land inside itself; and a recorded event under a changed profile
  policy, binding or credential (it was refused with exit 1). These stay
  exit 1: a landing the Stop does inside itself that fails (the turn now
  stays queued) or holds the turn; a span that cannot be read (now set
  aside, so later turns land); and a sessions document that cannot be
  written (the turn is now stored once).
- Numbering a turn and reading a conversation's first stamp on a FileStore
  read one line of the turn log instead of the whole log, in time linear in
  that line. A byte that is not UTF-8 elsewhere in the log therefore no
  longer refuses an append; a last or first line that is not UTF-8 is
  refused by its line number.
- Claude Code keep-warm says why a refresh was not answered and retries it
  once. The refresh receipt's `last_refresh` gains `attempt`, `unanswered`
  (Claude Code's `reason`, `error` kind and HTTP `status`, never a message)
  and `first_attempt`, and `outcome` gains `unanswered`; `/neosian-cache`
  shows the reason. A refresh not answered at all, with no tokens counted,
  after a timeout, an abort, an overload, a server error or an empty result
  is retried once 45 to 75 seconds later while the session is idle, nothing
  has superseded it (your own message does), keep-warm stays on, the model
  is unchanged, the usage checks allow it and the cache estimate has more
  than its 30-second margin left; a second failure pauses as before. A
  rate-limit refusal, failed authentication, an invalid request, a billing error,
  an unknown model, nothing to fork, or a refresh that counted tokens
  without verifying, is never retried.
- After a compaction the neosian line reads `context compacted`, adding
  `next message writes 16k+ tokens` when Claude Code counts the compacted
  conversation, instead of `cache paused · next message may be cold`. No
  request is made after a compaction.
- The usage figure on the neosian line stays current while a session is idle.
  Interactive sessions sharing an observation directory share their newest
  reading through `usage.shared.json` beside the session files (the
  reading's time and, per window, percentage and reset time, nothing else).
  A session takes it only when both 5-hour windows are current on the same
  reset, never on the weekly window alone (an account with only a weekly
  window does not share), and then only raises a window it holds, from a
  newer reading, keeping the later reset time; the notes and the checks
  before a refresh use it too. When the file's state cannot be told,
  `/neosian-cache` says the shared figure is unavailable here. The line adds
  the figure's age once it is older than ten minutes (`usage 85% (40m ago)`,
  or `(age unknown)` after the clock steps back a minute or more), and
  `/neosian-cache` always gives it. The receipt's `usage` gains `read_at_ms`
  per window. No request is made to learn the figure; an unreadable,
  half-written or future-dated file is ignored.

### Fixed

- History search on a FileStore no longer passes over a turn whose match
  comes from `İ` or the Kelvin sign `K`, which lowercase to `i` and `k`:
  the raw-line prefilter now knows the turn log spells them `İ` and
  `K`.

## [2.20.0] - 2026-11-21

### Added

- The `harness` MCP tool lets an agent start, follow, continue and stop a
  session in another installed harness (Claude Code, Codex or OpenCode)
  through that harness's own headless command, login and model:
  `start`, `wait`, `send`, `stop` and `list`. It is off by default and Unix
  only. To turn it on, add `[harness] enabled = true` to `config.toml` in the
  neosian home (`~/.neosian`, or `$NEOSIAN_HOME`) and restart the client.
  It is then listed on the stdio server (`neosian mcp`) outside a harness
  child; the HTTP `/mcp` door never lists it, and on Windows it is absent.
  `turn_seconds` (default 1800) bounds one turn and `max_children` (default
  2) the children open at once.
- The MCP server's registration name stays `neosian-memory` in every client.
  A planned rename to `neosian` is not part of this release, and existing
  registrations need no change.
- A child works in the MCP server's own directory when it lies strictly below
  your home directory, or in one you list in `[harness] directories` (exact
  paths). A server anywhere else, or with `HOME` unset or empty, refuses
  until a directory is listed and named. Every child gets `PWD` set to its
  directory.
- `read-only` is the default and the strongest each harness gives. Claude
  Code loads only your user settings and one MCP server, this neosian with
  every mount read-only, with Read, Grep and Glob as its only built-in
  tools. Codex runs its read-only sandbox with approval `never`, every other
  configured MCP server and its apps switched off, and neosian's entry
  running this neosian executable, never a wrapper the entry names, with
  every mount read-only; a server Codex lists without a usable name, or
  whose name an override cannot address, makes `read-only` refuse to start.
  Under a profile, only neosian's tools that cannot change state are
  allowed. OpenCode allows only reading. OpenCode loads no project or
  ancestor configuration or plugins in either mode, so nothing a `write`
  child writes runs in its own session. In `write`, Claude Code accepts
  edits inside the directory, Codex writes inside it only, and OpenCode
  edits files there except its own configuration and plugins. Nothing is
  relayed for approval; a denial appears in `events` only when the child's
  harness prints one, and otherwise only in the child's own words.
- The modes are not equally strong: Claude Code `read-only` still runs your
  user hooks and plugins; Codex's sandbox covers the commands it runs but
  not MCP calls or its built-in tools, and a Codex child does not start
  while neosian is registered in Codex over HTTP; OpenCode has no shell
  sandbox, so neither mode runs commands, and its `write` rules miss a case
  variant or a symbolic link out of the directory. `neosian docs harness`
  lists each limit per harness and mode, including that a `write` child in
  any harness can change files that tools run later.
- Each turn runs under a watcher that takes a checked plan, never a command:
  `neosian harness-watch` applies exactly the tool's rules (enabled, outside
  a child, a home directory, the same directory rule, store flags only in
  the forms `neosian mcp` accepts, never a store URL carrying user
  information) and starts only one of the three
  harnesses with its presets. The prompt reaches the harness on standard
  input. Ending a turn (stop, the turn limit, or the server exiting for any
  reason) ends the harness and every descendant it can find, each with its
  process group, signalling a process found earlier only while its start
  time is unchanged. After a normal exit the answer is there at once, and
  what is left in the group is ended after 20 seconds. Best effort: a
  process that detached beforehand can escape.
- Answers keep the child's words (`text`, `answer`), what neosian observed
  (`events`, structured) and neosian's own sentences (`notes`) apart. A
  Codex command is an event when it starts and again, under the same `id`,
  when it completes. Every text is bounded: 16 KiB of new text and of the
  answer, 32 events with the entries that state a cut, 4 KiB of an error, a
  `list` under 64 KiB as sent.
- The child is recorded by its own hooks. With `session`, the child's record
  hook writes `- parent: <id>` into its sessions document from
  `NEOSIAN_HARNESS_PARENT`; the server writes the line only into a document
  that did not exist when the child's session was announced, and says
  "Linked" only after reading it back. An announced session that already
  existed is reported and never linked. The record verb keeps parent lines at
  every Stop. The record check and the link were verified with stand-in
  harnesses running this release's hooks, not yet with a real harness. No
  wire, format, schema or error code changes. See `neosian docs harness`.

### Changed

- AGENTS.md's "State, not an agent runtime" rule now states its bounds for
  the harness tool: on an agent's explicit call and only when enabled,
  neosian starts another installed harness's own headless command; it holds
  no model key, chooses no provider, runs no loop of its own and schedules
  nothing.

## [2.19.0] - 2026-11-20

### Added

- `neosian setup --refresh` brings the registrations that already exist on
  this machine to the running release: the same clients and the same store
  selection, at the user level. It keeps each registered command line word for
  word and changes only what the release owns and needs to change. A hook group
  that already carries the neosian command is kept as it is, with any hooks or
  settings added to it; a missing event gains a new group, and an event the
  release no longer uses loses only the neosian hook. MCP entries gain members
  they lack, except OpenCode's `enabled`, and keep every value they have. The OpenCode and Pi adapters, the
  Codex skill and the Claude Code plugin are replaced when their bytes differ,
  and only for a client that runs this installation. Nothing already current
  is written, and a second run writes nothing. It connects no new client, adds
  no skill or plugin that was never installed or that Claude no longer lists,
  keeps `--codex-skills off` and `--claude-cache off`, and lists project files
  without editing them. A part it cannot change faithfully is left alone with
  the reason and the fix, and the run still succeeds: a registration for
  another installation or with words it does not write, a read-only file or a
  directory its owner cannot write, a dangling symbolic link, a locally edited
  skill, a statusline without the cache bridge, or a missing `claude` CLI. A
  managed skill deleted while its receipt says enabled is installed again;
  `--codex-skills off` keeps it away. Only a write that fails makes a client
  fail. Claude's plugin CLI runs before the refresh writes anything else for
  that client, so a CLI failure leaves none of its documents written; files the
  run wrote are put back unless the client changed them meanwhile, the report
  lists every file that still differs from before, and the exit is 1. Running it again retries and completes an interrupted refresh.
  `--json` prints one report and never prompts.

### Changed

- `neosian update` runs the installed release's `setup --refresh` once it has
  verified the install, and so does an `auto` install at interactive `status`,
  which prints the report on stderr. The refresh's output passes through as it
  runs, and a text update ends by saying that running clients use the new
  release once restarted. After a native update, setup needs repeating only for
  parts the report left alone. When a client's refresh fails while writing,
  `update` exits 1 and keeps the new binary; the retry is
  `neosian setup --refresh`. `update --json` now prints its one object after
  the install, with the refresh report as `refresh` (`null` when nothing was
  installed). The command an update runs on the new release, `setup --refresh`
  with `--json` for a JSON update, stays accepted by later releases. An update
  performed by 2.18.0 or earlier does not hand over: run
  `neosian setup --refresh` once after it, as after a package-manager upgrade.
- `setup --write` removes the neosian hook from the group that holds it and
  appends a fresh group at the end of the event, so other hooks that share the
  group are no longer discarded; a matcher set on that group no longer applies
  to the neosian hook. Client files that are symlinks are written at their
  target and keep their mode; a read-only file is still replaced, since setup
  is an explicit request, while the refresh leaves it alone. A dangling
  symbolic link is refused with that reason. Re-running Claude Code setup keeps
  the values set on its wrapped statusline.

### Fixed

- Recording hooks are recognized when the neosian executable's path needs
  quoting, as it does with a space in the path and with every Windows path.
  Before, `status` reported such hooks as missing, and running `setup --write`
  again added a second hook to each event, so each turn was recorded twice.
  If an event already holds the hook twice, run `neosian setup --write` once
  to leave one; the refresh reports the duplicate and leaves it alone.

## [2.18.0] - 2026-11-18

### Added

- `neosian login` connects a machine to a host with browser device
  approval or a headless credential. The host supplies workspace profiles
  that follow the checkout. Profiles refresh conditionally and the machine
  can revoke its credential with `neosian logout`.
- `neosian record pause <conversation-id>` discards an open profile turn and
  pauses that conversation on this installation. `record resume` follows the
  profile's capture policy from the next user prompt. Memory and skills remain
  available.

## [2.17.1] - 2026-11-17

### Fixed

- Memory search selects passages with bounded scratch space, even in long
  documents with frequent matches and headings. File and Postgres searches
  retain the same passage text, offsets, headings and ordering.

## [2.17.0] - 2026-11-17

### Changed

- Ranked search holds memory in proportion to its answer, not to how much
  stored text matches. History relevance used to read every matching turn
  whole before ranking; now it keeps a few facts per matching turn (where it
  is, its term counts and its length), ranks them, and reads back only the
  turns it returns. On Postgres both reads run in one read-only snapshot and
  the counting happens while the rows stream, so the database's statement
  and transaction timeouts cover it; on files each log is read a line at a
  time under the store lock. Newest order holds at most `limit` turns and on
  Postgres no longer reads the stored search text. Memory relevance and
  newest search work the same way: excerpts and passages are built only for
  the documents returned. Results are unchanged. Measured with `neosian
  serve` on Postgres in a container limited to 192 MiB: relevance over 600
  turns of 64 KiB, which used to be killed for memory, peaks at 16 MiB in
  0.26 s, and over 5,000 such turns at 14 MiB in 2.0 s. Memory search on
  Postgres reads its rows as one stream instead of one round trip per row.
- `neosian serve` writes every answer that grows with stored content (history
  search in every order, turn reads, projection reads, memory reads, versions
  and history) item by item into a spool while it reads the store: in memory
  while the answer is at most 1 MiB, then the whole answer in a private
  temporary file. It then releases the store (the file store's lock, a
  Postgres snapshot and connection) and sends the spool with its
  `Content-Length`. The bytes are those 2.16.0 sent, and so is every refusal
  2.16.0 made; the new ones are listed below. For searches and turn reads the
  server holds about one turn instead of the whole answer three or four
  times, and a slow client costs an open file and disk, never the store.
  Searches and turn reads come from the store a turn at a time; memory
  version and history pages and projection pages hold their page, and the
  hosted `/mcp` `continue_session` the whole conversation, as before.
  Measured with `neosian serve` on Postgres in a container limited to
  192 MiB: version 1 history search at limit 500 over 120 KB turns (a 60 MB
  answer), which peaked at 188 MiB in 2.16.0, now keeps 8 MiB resident and
  answers in 0.73 s; two at once, which killed 2.16.0, keep 9 MiB; four at
  once all complete, the container's limit filled only with the spools'
  reclaimable file cache.
- `NEOSIAN_MAX_TEMP_BYTES` (512 MiB by default) also bounds the part of one
  answer spooled to disk; a request whose answer is larger is refused with
  `value_error` naming the setting. The binary then asks again in smaller
  pieces, so its reads and searches are answered: size pages for history
  search and turn reads (only from a server that advertises them, and only
  after the unpaged request was refused, so ordinary requests are exactly
  2.16.0's), smaller pages for memory listings. A smaller request refused
  for its size too, or a stale relevance continuation, shows the first
  refusal; any other failure shows itself,
  and the candidate bound, which no smaller answer cures, is never asked
  again. Other clients can do the same with `page_bytes` or `limit`.
- `neosian serve` needs a writable, disk-backed temporary directory
  (`TMPDIR` on Unix, `TMP` on Windows) for answers over 1 MiB; a tmpfs counts against a container's
  memory limit. When it cannot spool there (an unwritable directory, a full
  disk, a directory removed in use), it finishes the answer in memory, as
  2.16.0 did, up to `NEOSIAN_MAX_RESPONSE_BYTES`, and refuses past that with
  `value_error`, which the binary answers in size pages: never a `500` or a
  cut body. It checks the directory at startup and says once on its log
  when it cannot spool. Each server keeps its spools under its own locked
  directory, removed when it stops. On Unix, startup checks ownership and
  the lock before removing a killed server's spools. On Windows the
  operator cleans up after a killed server. Spool disk has no total: it is
  the answers being sent at once, each within `NEOSIAN_MAX_TEMP_BYTES`, bounded only by
  the open-file limit.
- `memory/list_documents`, `memory/history`, `memory/versions` and
  `memory/redactions` asked for
  `limit: 0` check the request and read no rows (2.16.0 read the scope's
  whole history: 399 MiB on Postgres for 150 MB of versions, now 11 MiB).
- On Postgres, `NEOSIAN_MAX_RESPONSE_BYTES` (64 MiB by default) is checked
  against each row of every read alone, as its compact JSON; rows are never
  charged together, so every read 2.16.0 answered is answered, served or
  local. Database timeouts bound the reads; they no longer have anything to
  do with sending, which starts after the connection is released. The
  connection pool takes any free connection, and statements are prepared
  once per connection.
- One refusal remains, where no smaller answer exists: a single record
  larger than a budget (one Postgres row past `NEOSIAN_MAX_RESPONSE_BYTES`,
  one item past the spool budget), and a projection page past the spool
  budget, which wire 6 cannot split. Every HTTP request is at most 64 MiB
  and the file store refuses memory writes past `NEOSIAN_MAX_FILE_BYTES`,
  so at the default settings such a record comes only from local writes to
  Postgres, locally recorded turns, restores or direct SQL; raise the
  setting to read it.
- `neosian search` and MCP `search_history` turn each matching turn into its
  hit as it arrives instead of keeping every turn, and `recall_turn` keeps
  only the turn it shows. File-backed turn reads stream the log a line at a
  time and still refuse a malformed row anywhere in it.

### Added

- The optional storage capability `size_paging: {version: 1}` lets a client
  bound pages of `POST /v1/conversation/search_turns` (version 1, newest and
  relevance) and `POST /v1/conversation/read_turns` by size: `page_bytes`
  sets the ceiling, a page holds the whole turns that fit and always at
  least one, and an opaque `continuation` brings the next page. `limit`
  still bounds the total. Continuations bind the request and grant nothing;
  a relevance continuation refuses with `value_error` when the turns it
  ranked have changed. Requests without these fields are unchanged.
  Each search page repeats the search's scan, so paging a large search costs
  many times an unpaged one; turn reads page cheaply. Independent
  conformance cases specify it, and a service without it still passes. The
  binary's own remote client sends 2.16.0's requests and pages only to
  answer a request a server refused for its size.
- `NEOSIAN_MAX_PAGE_BYTES` (default 8 MiB, at most 1 GiB) caps the page a
  size-paged request is served; a client asking for more gets pages of that
  size.
- `NEOSIAN_SEARCH_MAX_CANDIDATES` (default 100,000, at most 1,000,000)
  bounds how many turns or documents holding a term one relevance search
  considers. Past it the search refuses with `value_error` and the message
  `resource limit NEOSIAN_SEARCH_MAX_CANDIDATES exceeded: more than N turns
  hold a search term; narrow the words or the time range`. `neosian search`,
  `neosian memory search` and the MCP `search_history` and `search_memory`
  tools add advice to use rarer terms, a time bound, a narrower path or one
  conversation. Newest and path orders are not limited this way. Each
  candidate costs its facts and the name it is read back by (its
  conversation's id, its document's path): at the default, a history search
  over 100,000 one-turn conversations peaks at about 33 MiB on files and 43
  MiB on Postgres, a memory search over 100,000 documents with 500-character
  paths at about 67 MiB. An operator serving several people under a memory
  limit can lower it to promise a ceiling.
- `make bench-memory` and a CI job measure the peak memory of one request
  per operation over an adversarial corpus on files and Postgres and fail
  above 32 MiB, answer-sized requests included: history search at limit 500
  over 64 KiB turns (141 to 143 MiB in 2.16.0) now peaks at 12 to 15 MiB, and
  reads that follow size pages to the end of a 600-turn conversation stay
  under 15 MiB. Two corpora at the default candidate bound, named by long
  conversation ids and long paths, have budgets of 56 and 88 MiB set from
  measurement.

## [2.16.0] - 2026-11-16

### Added

- History search ranks results. `neosian search` and MCP `search_history`
  return the best matching recorded turns first. A turn needs only one query
  term, so synonyms can share one query; rarer terms and more occurrences in
  less text score higher. Scores use memory search's BM25 arithmetic over the
  matching turns, computed at query time with no model or index; ties go to
  the newer turn. Files match with Unicode lowercase; Postgres matches with
  `ILIKE` under the database's collation exactly as before, newest is that
  answer within the bounds, and relevance counts over the stored searchable
  text with Unicode lowercase. Backends agree wherever the database's case
  folding agrees with Unicode lowercase, which includes all ASCII text.
  `--order newest` (MCP `order`) lists turns holding every term, newest first,
  as before. `--since` and `--before` (MCP `since`, `before`) bound turn time
  in either order; turns never change, so `--before` answers as of that
  moment. Relevance output names its order: an `order: relevance` line, JSON
  `order` with a `score` per turn hit and a `best match first` MCP footer.
- The optional storage capability `history_ranking: {version: 1}` adds
  `order`, `since` and `before` to `POST /v1/conversation/search_turns`; a
  relevance answer adds `scores` parallel to `turns`. Independent conformance
  cases pin the scores and bounds. Requests without these fields are
  unchanged, so the HTTP default stays newest first. Postgres needs no DDL or
  extension.

### Changed

- The `neosian search` and MCP `search_history` default is relevance order.
  Scripts that read newest-first output pass `--order newest` (MCP
  `"order": "newest"`), which keeps the previous output. When the history
  source lacks history ranking and no order was given, the agent doors answer
  newest first and report the fallback; an explicit relevance order or a time
  bound refuses there. Matching mailbox messages still need every term and
  follow the ranked turns, newest first among themselves, within the same
  limit; `--since` and `--before` bound them, and the annotations shown under
  a turn, by each message's creation instant, as they bound turns.
- The `search_history` tool description says a turn needs only one term,
  suggests adding synonyms to one query instead of dropping words, and
  describes `order`, `since` and `before`.

## [2.15.0] - 2026-11-15

### Added

- The Claude Code cache plugin tells the agent when a subscription usage limit
  is near, so it can stop at a clean point instead of being cut mid-turn. From
  Claude Code's own figures for the account's 5-hour and weekly windows, a
  notice at 85% and a wrap-up note at 95%, or when about ten minutes remain at
  the steepest recent pace, each reach the agent once per window as context with
  the next tool result or prompt; subagents get only the wrap-up note. The
  wrap-up note asks the agent to finish the edit in progress, start nothing new
  and say what is done and what remains, then suggests Claude Code's own
  scheduler for a continuation when the reset is within the wait horizon (six
  hours by default), or a handoff note when it is further away. The pace is
  the observed movement of the host's percentage, never a price estimate. All
  note text is plugin data.
- The neosian line shows usage once a window reaches the notice level, the
  `/neosian-cache` panel lists each window's percentage and reset and the last
  note, and the per-session refresh receipt adds percentages and UTC times.
  `usageNotes` in `/config` turns notes off and `waitHorizonHours` sets the
  horizon (1 to 10). Notes are guidance only: nothing
  submits a prompt, stops a turn or schedules work, and Claude Code's own
  wait-and-continue at a reached limit is unchanged. A Claude Code without the
  usage call keeps keep-warm as before. Figures are the host's estimates, an
  idle session's figure is stale and no quota saving is promised. Repeat
  `neosian setup --client claude-code --write` to refresh the plugin.
- Keep-warm waits for a usage-limit reset with the cache warm instead of
  spending the last of the limit. After each verified refresh the plugin reads
  how far each window's figure moved since its previous reading and keeps the
  last three; the smallest, between 0.1 and 2 points (0.5 before any), is the
  estimated cost of one refresh. While keep-warm can refresh in the session
  (the last observed cache was an eligible one-hour cache) and a reset is
  inside the wait horizon, it keeps a reserve of up to 5 points for the
  refreshes until then, so the wrap-up note comes at 95% less the reserve; the
  note still states the minutes to the limit itself, and a window that has had
  its wrap-up stays there until it resets. Keep-warm sends no refresh when the last
  recorded figure is at 99.5% or more, or at 95% or more with a far or unknown
  reset, and says when the host refuses one for a rate limit; a window past
  its reset never stops one, and otherwise refreshes are unchanged. After a
  wrap-up note an idle session kept warm shows `waiting for reset` while the
  next refresh would be sent, and the
  panel and the refresh receipt (`usage_cost`) show the last refresh's cost.
  That cost is an upper bound, since it includes other sessions' usage and an
  idle session's figure is stale; refreshes still use the limit, nothing is
  scheduled or submitted, and no quota saving is promised. The plugin is 1.2.0.

### Fixed

- Keep-warm and the neosian line come back after `/clear` or a resume in the
  same Claude Code process. Claude Code starts the next conversation under a
  new session id without the plugin's start event, so maintenance, the badge
  and the refresh receipt stopped for the rest of the process. The plugin now
  starts again from the new conversation's SessionStart, waiting for its first
  message with session controls back at their defaults and the receipt written
  under the new id. Usage notes keep their readings. A real exit still leaves
  nothing running. Repeat `neosian setup --client claude-code --write` to
  refresh the plugin.

## [2.14.0] - 2026-11-11

### Added

- Memory search hits in long documents carry up to three matched `passages`
  (`--passages N`, MCP `passages`, default 3 on the CLI and MCP): the windows
  holding the most query terms, each with its offset and nearest Markdown
  heading, skipping fenced code, frontmatter and the knowledge header. The
  version 1 `excerpt` is unchanged. The optional storage capability
  `memory_passages: {version: 1}` pins the window and heading rules, with
  independent conformance cases; requests without `passages` are unchanged.

## [2.13.0] - 2026-11-11

### Added

- Memory search ranks results. `neosian memory search` and MCP
  `search_memory` return the best matching current documents first, each with
  an integer `score`: BM25 over the same substring matching, computed at query
  time in the shared matcher with no model or index, so files, Postgres and
  remote services answer identically. A document needs only one query term,
  so synonyms can share one query. `--order newest` lists documents holding
  every term by last update; `--order path` keeps the previous listing and its
  cursors. `--updated-since` and `--updated-before` narrow any order by update
  time. Results name their `order`; mounts are ranked separately and their
  lists interleave by rank.
- The optional storage capability `memory_ranking: {version: 1}` adds `order`,
  `updated_since` and `updated_before` to `POST /v1/memory/search`. The scoring
  formula is pinned in `neosian docs wire` and covered by independent
  conformance cases. Requests without these fields are unchanged.

### Changed

- The CLI and MCP memory search default is relevance order. Scripts that page
  with cursors pass `--order path` (MCP `"order": "path"`); a cursor alone
  continues path order. When a selected remote source lacks memory ranking and
  no order was given, the agent doors use path order and report `fallback`.
- The `search_memory` and `search_history` tool descriptions guide agents. When
  results disagree, prefer effective approved knowledge, then the most recently
  updated document, and fix the stale one. Memory search suggests adding
  synonyms to one query; history search, still every-term matching, suggests
  two or three distinctive words and notes that a later turn can supersede an
  earlier one.

## [2.12.2] - 2026-11-11

### Changed

- The binary's dependencies are refreshed. The TLS root store moves to
  webpki-roots 1.0.12, with rustls-pki-types 1.16 and ureq 3.5.1, and the
  pattern engine to fancy-regex 0.20.1, whose lookaround and conditional
  fixes leave neosian's own patterns matching as before.
- The container image's distroless base moves to the current
  `static-debian13:nonroot` digest, and its builder to the current
  `rust:1.99.1-alpine` digest, whose musl the static binary links.
- Releases build with cargo-dist 0.34. The bundled updater behind
  `neosian update` moves to axoupdater 0.10.3, which carries refreshed
  certificate lists and reads the same install receipt. When the raw
  `neosian-installer.sh` is allowed to edit `PATH`, its `env` helper now
  lives beside the receipt in `~/.config/neosian` instead of the install
  directory, and the installer migrates an older one. The `install.sh`
  entry point leaves `PATH` alone and is unaffected.

## [2.12.1] - 2026-11-04

### Fixed

- Codex setup installs `$neosian-upkeep` as a native skill so upkeep can be
  selected in the prompt picker. The entry loads the live `builtin:upkeep`
  MCP workflow in the existing conversation and respects profile selection,
  mounted authority, approval and paused-writer requirements.
- Setup previews, checks, updates and removes its native skill files with
  ownership receipts, preserving foreign files and refusing local edits or
  symlinks. `--codex-skills off` persists an opt-out; `on` re-enables it.
  Missing or outdated entries fail `setup --check`. CI exercises installation
  and discovery with the official Codex CLI without starting a model turn.

## [2.12.0] - 2026-11-03

### Added

- `native-memory add/list/sync/remove` explicitly registers Claude Code or
  Codex Markdown for automatic local capture through existing record hooks.
  Session start, prompts, completed tools and stop catch file changes without
  requiring the agent to call MCP. Supported hook responses remind the agent
  to use neosian memory; imported bodies stay behind memory tools.
- Registrations bind the source, client, project, local store and mounted scope.
  Capture defaults off, uses bounded scans and leaves host files untouched.
  Each FileStore copy, version, change event and receipt recovers together;
  unchanged files add no versions, and independent edits, deletion, erasure,
  occupied destinations or lost receipts refuse replacement. Partial results
  remain inspectable and retries recognize completed captures.
- A new `native-memory` guide documents source selection, explicit consent,
  background-write timing, source retention and recovery. The bridge supports
  FileStore without profiles; profile and remote capture contracts are unchanged.
  Upgrade all writers before enabling native capture. No wire, memory format,
  Postgres schema, model dependency or continuous watcher is added.

## [2.11.1] - 2026-10-31

### Fixed

- `neosian update` installs an available native binary update immediately,
  regardless of the passive update policy. `--check` remains a preview and
  `--write` remains accepted; combining them is rejected. Installation ownership,
  stable-release and major-version safeguards still apply, and the installed
  version is verified after the updater completes.
- Claude Code's cache display uses lowercase `neosian` and a compact status
  above the prompt, without a warning icon for a healthy cache. Narrow terminals
  wrap instead of truncating. `/neosian-cache` opens complete refresh details in
  a dismissible panel outside the conversation. Other plugins' display content
  is preserved. Refresh timing and cache eligibility are unchanged.

## [2.11.0] - 2026-10-31

### Added

- Claude Code setup installs the bundled `neosian-cache` mod using the public
  plugin CLI, preserving an existing statusline through an observation bridge.
  An observed one-hour subscription cache defaults to maintenance near minute 55
  while idle, until the session closes. Cold, uncertain or changed caches wait for
  ordinary user activity. Hidden host requests leave the main conversation and
  Neosian memory untouched. A badge reports estimates and actual refresh usage;
  `/neosian-cache` provides status, on/off and optional duration controls.
- `setup --claude-cache off` disables the integration and restores its owned
  statusline. `status` and `setup --check` inspect plugin assets and bridge
  configuration. Persistent plugin preferences and explicit API opt-in remain
  host-owned. Neither cache-hit guarantees nor subscription quota savings are
  promised; unexpected request receipts stop subsequent automatic attempts.
- Standalone `statusline --client claude-code` displays estimated cache warmth,
  expiry and cold rebuild tokens alongside actual last-main-request cache
  reads/writes and misses. Without `--bridge`, it is stateless and independent
  of memory. Neither path makes model or network requests.

## [2.10.0] - 2026-10-28

### Added

- Agent reads leave a local heat log. A document body shown by the MCP memory
  tool's `view`, or delivered by an included knowledge `read`, writes one row
  per MCP session and document under `<home>/heat/`, beside the store and never
  in it or on the wire. The index, listings, mailbox documents, the shell,
  maintenance, search and export write nothing. `memory heat [PATH]` reports
  distinct sessions over 7 and 30 days, all time and the last read, most read
  first, with the never-read count; upkeep `scan` findings carry the same four
  fields. Delete, rename and redaction scrub or move the rows;
  `NEOSIAN_HEAT=off` stops writing. The index and search order are unchanged.
- `memory heat PATH --related` lists the documents read by the sessions that
  read one document, each with how many logged sessions read it at all, so a
  document every session opens can be discounted. It counts the heat log's
  unfolded rows across mounts and reorders nothing.

### Changed

- The container image's distroless base moves to the current
  `static-debian13:nonroot` digest.
- The pinned Rust toolchain moves to 1.99.1, so building from source now
  requires Rust 1.99.1 or newer (`rust-version`).

## [2.9.0] - 2026-10-25

### Added

- `setup --check` inspects saved MCP/hook registrations and probes the running
  binary through MCP initialization, tool discovery and a temporary memory
  write/read. It cleans up the temporary store and reports incomplete settings,
  stale executables, mismatched storage and duplicate hook files.
- Setup/status report running, selected, PATH and registered executable paths,
  storage/profile selection and capture policy. Checks expose missing credential
  variable names without values. Configured storage access and live client/hook
  delivery remain explicitly unverified; no model call or registration rewrite.
- Installer next steps and embedded guides connect preview, write, check and
  client restart/trust, using the installed binary's exact path.

### Changed

- Knowledge import/check/export defaults increase to 10,000 documents and 256 MiB,
  with explicit configurable document, byte and staging budgets. Imports stage
  bodies on disk, compare full destination hashes and preserve partial receipts;
  exports publish complete staged bundles. Existing wire-6 pages serve bulk reads.
- File document paging/search retain bounded path pages. Postgres search fetches
  one candidate at a time from the same query snapshot, with an expanded-row byte
  guard. HTTP responses and decoded memory files have configurable byte budgets.
- Exchange receivers can grow beyond 1,000 retained paths through bounded deltas.
  Defaults are 100,000 retained paths and 1 GiB of artifacts. Artifact hashes and
  redo plans stream without copying untouched bodies into memory. Format-1 bundle
  bounds, receipt fingerprints and recovery/erasure guarantees remain unchanged;
  lowering preparation budgets does not prevent committed recovery.

### Fixed

- Codex registration discovery parses its complete TOML document, so valid MCP
  entries are recognized by status and setup checks.
- Diagnostics refuse malformed HTTP endpoints without repeating inline
  credentials or query values from client configuration.

### Removed

- Legacy v1 YAML metadata converter and its release packaging. Python is now
  used only for development and tests. Supported storage formats and explicit
  refusal of unsupported metadata remain unchanged.

## [2.8.0] - 2026-10-24

### Added

- One-way exchange format 1 and CLI snapshot/delta/inspect/apply/status for an
  authorized tracked scope on files, Postgres or HTTP and an explicit local
  FileStore replica. Source export requires paused writers; apply previews first.
- Current envelopes, skill/knowledge content and JSON metadata travel with source
  versions, actors and UTC times. Source history bodies, lifecycle records, raw
  turns and bindings are excluded. Receivers retain their observed revisions.
- Atomic receiver data/erasure/checkpoint recovery, idempotent last-bundle replay,
  local conflict detection and explicit stale/out-of-order/missing-checkpoint
  refusal. Source gaps or resets require a fresh snapshot in an empty replica.
- Exchange schema/guide and independent source-authority, multi-page, corruption,
  process-kill, concurrent-apply, physical erasure and Postgres-source contracts.

### Compatibility

- Existing format 1, wire 6, Postgres schema 4 and error identifiers remain.
  Receiver roots add a private exchange receipt to redo recovery; stop older
  writers before upgrading. Full archives remain separate. No remote apply,
  bidirectional merge, raw-turn synchronization or managed service is introduced.

## [2.7.0] - 2026-10-25

### Added

- Durable per-scope change-feed version 1 over CLI, MCP and optional wire-6
  routes. Stable event IDs reference memory, skill and shared-knowledge changes,
  including rename/delete/erase. Bounded opaque cursors, baseline/restore markers,
  explicit retention/reset gaps and operator retention preserve replay semantics.
- File memory mutations and scope restores use a private durable redo journal;
  the next cooperating storage call recovers interrupted state and event writes.
  Postgres couples mutations and events transactionally when its optional
  operator-owned changes extension 1 is installed on schema 4. No automatic DDL.
- Optional mailbox context pins a mounted current document/version and accepts a
  descriptive change ID. Existing operations, occurrence fences and claim leases
  remain; references neither copy content nor grant authority or start agents.
- Shipped changes guide, schemas and independent replay, concurrent writer,
  retention, revoked-authority, process-kill and transaction rollback contracts.

### Compatibility

- Existing data formats 1, wire 6, Postgres schema 4 and reserved runtime event
  names remain. Stop old writers before upgrading; pause and restart all writers
  when installing the Postgres extension. Conversation and whole-batch operations
  retain their separate guarantees. References are audit metadata after erasure.

## [2.6.0] - 2026-10-24

### Added

- Optional governance format 1 for shared procedures and decisions: ownership,
  draft/approved/superseded state, content-bound review, UTC effective/expiry
  dates and explicit supersession links. Review labels describe attribution;
  authenticated scope grants remain authority.
- CLI `knowledge govern/read`, MCP `knowledge` and `schema governance`.
  Review changes prepare source-preserving S5 proposals and use its separate
  approval/apply, current-state guards and interrupted-run inspection.
- Explicit all/effective/approved retrieval selection, optional profile mount
  policies and optional wire-6 knowledge-policy version 1. Filtering precedes
  search matching/paging and covers profile memory context and selected skill
  graphs. Raw authorized reads/history/export remain inspection surfaces.
- Independent review-hash, policy precedence, time-boundary, reference,
  revocation and physical erasure contracts across files/Postgres/HTTP, plus
  a shipped governance guide. No new storage schema, runtime or host account
  model; expiry never deletes content and copied data needs separate erasure.

## [2.5.0] - 2026-10-24

### Added

- `upkeep scan/prepare/inspect/apply`, MCP `upkeep_review`/`upkeep_apply` and
  a format-1 proposal schema. Bounded scans flag empty, duplicate, stale-review
  and structurally inconsistent memory; the user's agent supplies judgment.
- Source-preserving corrections, consolidation, attribute/reference repairs,
  retained-revision recovery and aged empty/exact-duplicate deletion. Apply
  previews by default and requires a separate approval digest plus current
  permissions. Proposals bind logical sources, versions and full snapshots,
  including collection rules, metadata and erasure state.
- Partial-write receipts and inspection after interrupted or lost-response
  outcomes, with stale-proposal refusal and explicit fresh-review recovery.
  Apply requires paused writers; no batch atomicity or concurrent-erasure
  guarantee is added. Existing formats, wire 6 and Postgres schema 4 remain.

### Changed

- The shipped upkeep skill guides proposal review and authorized application.
  Legacy deterministic maintenance now also protects sessions, handoff and
  collection definitions, including case aliases.

## [2.4.0] - 2026-10-24

### Added

- `skill` management for Markdown/directory import and export, discovery,
  inspection, validation, loading, expected-version edits, textual diffs and
  explicit recovery to a retained root revision. Changes preview by default.
- Portable text resources, checked hashes, bounded dependencies and collection
  associations in readable versioned knowledge metadata. Existing knowledge
  imports now remain recognizable as skills. No scripts are executed.
- Explicit profile skill selection and current source/version/hash pins.
  Changed, unavailable or erased revisions refuse until deliberately reviewed
  and repinned/unpinned; supporting files and selected dependencies are checked.
  MCP tools/prompts show source and revision details for managed/profile skills.
- Skill format-1 schema and additive optional profile `skill_pins` contract.
  Legacy unpinned profiles and skill precedence remain compatible. State formats,
  wire 6, Postgres schema 4 and mount permission meanings remain unchanged.
  Skill mutations/export require paused writers and report partial receipts.

## [2.3.0] - 2026-10-24

### Added

- Scoped `knowledge import/collection/validate/references/export` workflows
  for UTF-8 Markdown and documented knowledge bundles. Imports preview by
  default with explicit destinations, provenance and fail/skip/replace
  conflict policies, across files, Postgres and remote/profile sources.
- Optional collection field rules and deliberate document references stored
  as readable versioned content. Reference resolution respects mounted read
  authority; validation reports actionable document/field failures. Rules
  are advisory and do not change raw storage write or permission semantics.
- Knowledge format-1 schema and docs, checksummed current-document exports,
  strict format/duplicate-key/input-containment checks, and protection for
  lifecycle paths, redacted documents and deleted destinations. Full-history
  archives retain their existing restoration guarantees; apply/export of
  knowledge requires paused writers and reports partial apply receipts.

## [2.2.0] - 2026-10-24

### Added

- Current-memory keyword search through `memory search`, MCP `search_memory`
  and optional HTTP `memory/search` version 1. Paths, content and explicitly
  selected metadata string values use the same Unicode 17.0.0 matching on
  files, Postgres and remote services. Existing history search is unchanged.
- Bounded excerpts, mounted references, source/scope/path, version and actor
  provenance, with stable path ordering and opaque cursor pagination. Each
  page rechecks authority and reads current storage; erased/deleted content,
  old versions, session and mailbox records are excluded.
- Optional custom-storage search conformance, raw authorization and malformed
  response checks, and direct CLI/MCP/Postgres lifecycle cases. Reference
  search retains no derived index or cache and requires no schema migration.

## [2.1.0] - 2026-10-24

### Added

- Portable TOML workspace profiles, stable UUIDs, explicit source/mount/skill
  selection and machine-local file, Postgres or HTTP bindings. Import/export
  excludes endpoints and credentials and does not create a selection.
  Replacing an already selected alias applies on its next invocation.
- Bounded index/full/none context with source provenance; profile-aware CLI,
  MCP, setup/status and all six client integrations. History is explicitly
  selected and checked before reads, search, projections and continuation.
- Opt-in server grants for exact memory-scope read/write and conversation
  read/append authority. Grants intersect token allowances and expose a
  separately versioned optional capability on wire 6. Constrained clients
  use local stdio MCP bridges; grant-enabled HTTP MCP remains refused.
- Capture off by default for new profiles, with explicit local/shared consent
  in both profile and binding. Selected fields and deterministic filters apply
  before spool, transport and summaries. Workspace conversation IDs preserve
  source identity; changed policies or bindings retain pending spans locally.
- Profile/grant JSON Schemas and embedded guidance, with independent portable
  machine, HTTP authority, capture and Postgres contract tests. Stored formats
  1, wire 6, schema 4 and profile-free recording remain supported.

### Fixed

- Constrained legacy HTTP searches and redaction-trail reads can no longer
  authorize an unbounded read using an ignored scope or conversation-ID field.

## [2.0.1] - 2026-10-24

### Fixed

- The docs manifest build accepts Windows CRLF checkouts while the printed
  pages retain the same LF output as other platforms.
- The frozen status replay now supplies its own PATH executable. Its original
  captured bytes remain unchanged; installation paths compare by their fixture
  role, with additional exact PATH ordering and shadowing checks.

The 2.0.0 tag's publication failed at the Windows build. This is the first
published v2 package; its major-version boundary is described below.

## [2.0.0] - 2026-10-24

### Changed

- Neosian is the Rust memory/context core with CLI, MCP and HTTP interfaces.
  Cargo's workspace version is authoritative. Canonical prompts, client
  adapters, docs and schemas live in `assets/`; the binary embeds them.
- Python is development and optional migration tooling only. Independent
  contracts and 261 frozen Python 1.13.0 reference cases replace the live
  Python differential oracle. File/Postgres corruption, concurrency,
  transport, operator and client checks preserve retained behavior.
- Releases publish native binaries, npm, crates.io and GHCR, plus checksummed
  docs JSON and a standalone HTTP conformance archive. The website consumes
  the docs artifact. There is no new PyPI release or maintained v1 line.

### Removed

- The Python distribution and public SDKs, agent/provider runtime and
  catalog, chat/TUI, playground, runtime guardrails, agent evaluation and
  model-driven reflection. There is no Rust embedding API.
- `configure`, `chat`, `playground`, `eval`, `reflect` and maintenance's
  model option. Bare `neosian` prints help. Custom storage integrates over
  the published HTTP contract instead of Python subclassing.

### Added

- Native deterministic `memory maintain`: preview empty/duplicate cleanup
  with `--dry-run`, respecting mount permissions, age and protected paths.
  Applying cleanup requires pausing other writers; wire 6 has no conditional
  delete or whole-plan transaction.
- MCP `docs` and mounted, bounded `memory_history` tools, plus the `upkeep`
  skill for the user's own agent. No model is executed by the core.
- `schema state|wire|errors|postgres`, format-1 JSON Schema, wire-6 OpenAPI
  and an explicit active/reserved error identifier inventory. Conversation
  errors retain their `agent_conversation_*` identifiers.
- An optional metadata converter for JSON-compatible block YAML, with full
  selection validation, exclusive backups and atomic per-document writes.
  Migration docs cover homes, histories, clients and tokio-postgres DSNs.

### Fixed

- FileStore checks containment across memory, history, conversation,
  search, erasure and restore paths. Erasure preflights selected sidecars
  before rewriting content. These checks do not claim crash transactions
  or protection from uncooperative filesystem races.
- Postgres erasure refuses unsupported affected memory, turn and projection
  formats before modifying any selected rows; memory mutations also reject
  invalid zero format markers.
- Wire writes and renames reject unsupported metadata before mutation.
  Nested JSON metadata survives archive and wire round trips.
- A negative history-version cursor no longer causes HTTP 500. Paging docs
  distinguish memory cursors, explicit conversation bounds and automatic
  projection pages that preserve a whole turn even above 500 entries.

Memory, turn and mailbox formats remain 1, Postgres schema 4 and storage
wire 6. Existing versions, actors, timestamps, metadata and erasure records
are retained. Every legacy error identifier stays permanently reserved.
Read `neosian docs migration` before upgrading v1 installations.

## [1.13.0] - 2026-10-24

### Added

- The Rust binary provides all ten `messages` commands, sharing their
  lifecycle with MCP. Messages, history search and session continuation
  work on files, direct Postgres and either state process through `--url`.
  The CLI page names the implementation for every command. Model-bearing
  commands print the Python shell's install command before opening a store.
- The Rust binary and container support Postgres for the state process,
  recording, MCP, memory and operator commands. Python and Rust share the
  shipped SQL statements and schema; neither server applies DDL. TLS
  verifies certificates and hostnames, with `PGSSLROOTCERT` for a private
  CA bundle. Both conformance kits, paging, archives and mixed-worker races
  run through the Rust server on isolated Postgres schemas.
- The Rust binary provides `audit`, `export`, `import`, `redact` and
  `prune`, with the Python shell's reports and refusal tiers. Imports
  preflight every selected target before restoring the first unit;
  archives preserve actors, timestamps, metadata and erasure trails.
  Whole-conversation erasure also blanks sessions documents across scopes.
- Binary `memory` commands, including `versions`, `redact` and `revert`,
  and these operator verbs accept `--url` with `NEOSIAN_CLIENT_TOKEN`.
  Remote ledger reads follow every page, and turn erasure checks the
  server's negotiated capability before sending a request.

### Fixed

- Rust wire documents preserve nested JSON metadata and quoted keys
  containing colons through reads, mutations and archive restores.
- Live MSI verification quotes installation property values using Windows
  Installer syntax and prints installer logs on timeout. The verification
  workflow can check an existing release with a corrected verifier.

## [1.12.2] - 2026-10-23

### Fixed

- The binary's embedded docs use the same LF line endings on Windows
  and Unix, even when built from a Windows checkout. Live release checks
  decode output explicitly as UTF-8 and compare its original line endings.

## [1.12.1] - 2026-10-23

### Fixed

- The npm publication command treats the generated archive as a local
  file instead of a GitHub repository shorthand. The npm channel did not
  publish 1.12.0. Native npm rehearsals now execute the workflow's actual
  publication command in dry-run mode before testing installation.

## [1.12.0] - 2026-10-23

### Added

- Release publication for the binary's npm and crates.io channels.
  The Rust source package carries the same assets as the wheel and builds
  independently of the repository. Homebrew distribution and platform
  signing remain deferred.

- The Rust binary provides standalone `mcp install` and `record install`,
  with the existing fragments, scoped registration, safe writes and
  client-owned file rules. MCP includes Claude Desktop's registration.
- Binary `update` checks stable GitHub Releases, caches checks separately
  from Python, and invokes the adjacent cargo-dist updater with the checked
  tag only when its receipt matches this installation. New majors and
  pre-releases over stable releases are refused when applying; containers
  print a pull command. The shared update policy defaults to off.
- Both status implementations name competing executables on PATH and
  distinguish a registered binary from a Python interpreter. JSON retains
  existing fields and adds `executable_kind`, `path_executables`, and
  `shadowing`. No migration of the home is needed.
- The Rust binary provides `setup`, `status`, and `configure` over the
  existing home. Setup supports all six clients, per-machine and project
  registration, explicit client directories, and client-owned CLI writers.
  Status reads both registration levels and reports provider sources and
  the newest session. Configure reads keys from stdin, preserves other TOML
  tables, and writes private files. Each implementation registers itself
  by default; `--binary PATH` selects an explicit binary.
- Differential tests compare the six clients' registration files, previews,
  writes, transitions, refusals, credential configuration and status
  findings under isolated homes and client CLI stand-ins.

### Changed

- The curl installer defaults to the native binary, with mandatory SHA-256
  tooling, its own directory and a PATH link when the name is free. Existing
  Python shims are preserved. `--python` keeps the uv installation, and
  `--find-links` continues to select a local Python wheel. Missing argument
  values and malformed versions are refused before downloading. An explicit
  Python install can replace this installer's PATH link while preserving
  the binary in its own directory.

- An explicit `update --check` only reports, even when the update policy
  is `auto`, unless `--write` is also supplied.
- Malformed configuration files have the same diagnostic in both
  implementations, naming the file and `neosian configure --delete` as
  the recovery command without parser-specific text.

## [1.11.0] - 2026-10-22

### Changed

- The container image runs the static Rust state process on a digest-pinned
  distroless base, with no Python or shell. It keeps `/data`, UID 1000,
  port 6367, `NEOSIAN_INSTALL=container`, the token requirement and the
  graceful shutdown path. The binary performs its own `/health` probe;
  container conformance and release smoke runs require Docker's health
  status to become healthy. Native amd64 and arm64 release legs check
  `neosian version` before publishing.
- The image supports FileStore only until R4 adds its Postgres backend.
  Existing Postgres container deployments must retain their earlier image
  or use the Python server with `neosian[postgres]` installed. Both server
  implementations serve all twenty-one storage routes at `WIRE_VERSION` 6;
  the topology and wire pages name their backends and MCP protocol support.

### Added

- The Rust binary's `record` and MCP stdio commands accept `--url`,
  using `NEOSIAN_CLIENT_TOKEN` to reach either state-process implementation.
  The client checks `WIRE_VERSION` before storage calls, follows listing
  pages, preserves structured store errors and uses verified HTTPS with
  30-second transport timeouts. `SSL_CERT_FILE` selects custom CA roots.
  Recording keeps its spool locally until the remote landing succeeds;
  transport failures are not retried. Other binary commands gain remote
  selection with their later phases.
- Remote differential coverage runs the hook and MCP corpus through all
  four Python/Rust client-server pairings, including recorded spans,
  outage recovery, multi-page reads, version-skew refusal and verified TLS.
  The TLS dependency notices accompany the binary archives.
- `neosian serve` from the binary (R2 slice A, the wire in Rust; DESIGN
  §18, §39.11): the state process's twenty-one `/v1/` routes and the
  handshake at `WIRE_VERSION` 6 over the file store, on axum. The
  envelope, the typed parameters, the paged listings (byte-equal cursors,
  so a client may resume a page from either server over one home), the
  bearer gate with its token table and allowances, the body ceiling and
  the four `store/*` routes answer as the Python door answers them; the
  Python conformance kits run green over `RemoteStore` against it. A
  store only the Python shell reaches says so: with
  `NEOSIAN_POSTGRES_DSN` set the verb exits 1 naming `uv tool install
  neosian`. The two shutdown lines are printed on SIGTERM and the
  process exits 0 after draining.
- `/mcp` from the binary (R2 slice B, #370): with mounts, `neosian serve`
  speaks MCP over streamable HTTP as the Python door's SDK does in the
  handshake era (2024-11-05 to 2025-11-25): `initialize` opens a session
  whose id every answer carries, a request is answered as one SSE frame,
  a notification is taken with 202, GET holds the session's standing
  stream, DELETE ends it, and an idle session is forgotten after thirty
  minutes. The one deliberate difference: a request stamped with a
  2026-era protocol version is refused in the spec's own shape
  (`-32022 Unsupported protocol version`, naming the four versions
  served), which the SDK's client reads as a legacy advertisement and
  falls back to `initialize`; the Python door serves the 2026-07-28
  single-exchange era through its SDK. The bearer gate, the allowance's
  refusal and the body ceiling cover the surface as on the Python door.
- The differential tier replays the wire: a `serve` case spawns each
  door's state process over its copy of the seeded home, holds an
  exchange list with it and compares the answers and the home after
  SIGTERM; the corpus grows from 147 to 178 cases with the goldens' and
  probes' exchanges, the token table and the grammar tier's refusals,
  and both kits run against the binary in the same tier
  (`tests/differential/test_kits.py`). The mixed-home test gains a
  client's writes through one door's state process read by the other.
  Since slice B (#371) the tier reaches `/mcp` too: an exchange carries
  the session an earlier answer minted (`{session:N}`), an SSE answer is
  compared as its frames, the corpus holds a session's handshake, tools,
  prompts, refusals and writes read back through the wire (184 cases),
  the mixed-home test reads a session's writes from the other door, and
  neosian's own `McpServer.http` connects to both doors and compares what
  it lists and reads.
- The image names the backends it serves (`LABEL
  ai.mausa.neosian.backends`, R2 slice B, #372) and
  `scripts/container_test.sh` runs one leg per name, skipping the
  Postgres leg by the label or the unset DSN and saying which; the file
  leg starts the container with a scope mounted, so `/mcp` is served and
  the `external_server` tier initializes over the socket. The Rust image
  declares `file` until R4.

### Fixed

- Rust wire-client loopback fixtures explicitly make accepted sockets
  blocking. On macOS they could inherit the listener's nonblocking mode
  and fail before request bytes arrived.
- `neosian serve --actor` with an actor outside the grammar is refused at
  exit 2 like every other store flag; it was a traceback at exit 1 once
  the server built its app.

## [1.10.0] - 2026-10-17

### Added

- The file store in Rust, and `neosian memory` from the binary (R1, the
  hot path; DESIGN §39.3): the binary reads and writes the home the
  Python side does. The six commands (`view`, `create`, `str_replace`,
  `insert`, `delete`, `rename`) and the operator verbs `versions`,
  `redact` and `revert` answer byte for byte as the shell does on a pipe,
  their `--json` envelopes parsed-equal, and leave the same documents,
  version rows and redaction trail, so either implementation continues a
  history the other began. Every call takes the root-wide advisory lock
  the two share. The store flags are the shell's: `--root`, `--scope`,
  `--mount`, `--actor` and `--json`, and with none the home and the
  working directory's layout. An invocation refused at exit 2 carries
  the binary's own grammar text; `maintain` is not in the binary yet;
  and a store only the Python shell reaches says so: with
  `NEOSIAN_POSTGRES_DSN` set the verb exits 1 naming `uv tool install
  neosian`.
- The differential tier tells a verb with subcommands apart by each of
  them (`memory view`). The corpus grows from 61 to 108 cases with the
  store's read and write rulings (ranges, redaction, an index past its
  budget, the derived layout, read-only and edit-only mounts, conflicts,
  the undo) and the grammar tier's refusals, compared by their sentence
  (argparse's usage block is the Python grammar's own); the mixed-home
  test gains a script the two doors take turns on: one document through
  every mutation, the writer changing at each step.
- `neosian search` and `neosian continue` from the binary (R1 slice B,
  DESIGN §39.3): the turn log, the one search rule and its file scan,
  the hit renderer, link handles, the log projection, the sessions
  documents and the handoff baton are read by the binary, and the two
  verbs answer byte for byte as the shell does on a pipe, their `--json`
  envelopes parsed-equal: every hit, snippet, verbatim turn, tool line,
  fold and frame the same. Both are reads, the note left pending; the
  record verb and the MCP server bring the writes. The link-handle
  grammar is the Python regex carried verbatim onto a backtracking
  engine (`fancy-regex`). The corpus grows from 108 to 128 cases (eleven
  `search`, nine `continue`), and the mixed-home test gains two baton
  scenarios.
- The mailbox is read by the binary (R1 slice C, DESIGN §34, §39.10):
  a message document as the mailbox writes it, every version's outcome,
  the summary line and the annotation. `neosian search` from the binary
  merges message hits and annotations as the shell does, so a home with
  a message about a conversation answers the same from either door; the
  corpus gains the two cases. The mailbox's writes land with the
  `messages` tool.
- `neosian record` from the binary (R1 slice C, DESIGN §39.3, §39.10):
  the four hook events of every client row (Claude Code, Codex,
  OpenCode, Pi, Muse, and Cursor's native vocabulary), the spool and the
  session lock, the Stop landing (one turn by `<agent>:<session_id>`,
  the sessions document, a pending baton linked) and the SessionStart
  block (the index, the note, where we left off, the session identity
  and the inbox) byte for byte as the Python door prints it, each
  client's response shape included, the `--json` envelope
  parsed-equal. The mailbox's reads ride along: the unread listing a
  session may read, its lineage, the delivery frame on a prompt or
  tool round. The two plugin-only writes (`MailboxPoll`,
  `MailboxDelivery`) and the lineage note of a `continue_session`
  round wait for the `messages` tool; the binary answers the two
  events with exit 1 naming the Python shell. The latency gate reads
  green on all four events over the reference home (UserPromptSubmit
  and PostToolUse under 3 ms, Stop 7 ms, SessionStart 23 ms; the Python
  door 200 to 580 ms): the link-handle scans read only the runs of text
  that can hold an atom, the answer pinned against the full scan. The
  corpus grows from 130 to 138 cases, and the mixed-home test gains a
  span from one door read by the other and a handoff round linking the
  baton from either door.

- `--binary PATH` on `neosian setup`, `neosian mcp install` and `neosian
  record install`: the registration names that executable in place of the
  interpreter and takes the verb form (`PATH record …`, `PATH mcp …`), so
  the neosian binary's hooks and MCP server can be wired on a machine
  where the Python shell runs `setup`; a path that is not a file is
  refused at exit 2, and a plain `setup --write` restores the
  interpreter.

- The MCP server from the binary (R1 slice D, DESIGN §39.3): `neosian
  mcp` serves the state set on stdio with the Python server's name, its
  eight tools (`memory`, `list_skills`, `load_skill`, `messages`,
  `recall_turn`, `search_history`, `continue_session`, `handoff`), every
  valid store skill as a prompt and the wheel's `handoff` skill after
  them, the instructions a hooked client's actor selects, and the same
  JSON-RPC answers as the Python SDK gives, parsed-equal: the
  capabilities, a request before `initialize` refused, an unknown method
  and an unknown prompt as the spec's errors, a mistyped argument as the
  same corrective sentence. The store flags are the shell's; `install`
  stays the Python shell's until R3. One newline-delimited loop on std
  (no SDK) and `uuid` for message ids and claim tokens.
- The mailbox's writes from the binary (DESIGN §34): the `messages` tool's
  `send`, `ack`, `claim`, `renew`, `release`, `complete`, `snooze` and
  `cancel`, each transition fenced as the Python side fences it and
  written against the version read; a `continue_session` round declares
  its lineage (`message-links/`) so an addressed message reaches the
  successor before the recorder's Stop; and the plugins' `MailboxPoll`
  and `MailboxDelivery` events answer from the record verb, one wake
  reserved per poll.
- The differential corpus grows to 147 cases: nine MCP sessions (the
  reads, the skills and prompts, recall and search with the mailbox
  merged, the messages tool's writes, a continue that picks the baton up,
  a request before `initialize`, a hooked client's instructions, the
  mount policies) and the plugins' two events; the mixed-home test gains
  a continue over MCP read back by the hooks and a mailbox written over
  MCP read by the search verb and the plugin's poll; the latency gate
  measures `initialize` from the binary.

### Changed

- Record the first dispatched board since 1.2.0 on the shipped rows,
  dispatch #23 at 1.8.0: gpt-6.1-sol 41/48, claude-sonnet-5-5 44/48,
  claude-haiku-5-5 47/48 (the row's first dispatched board), grok-4.6
  46/48, gpt-oss-120b 37/48, qwen-3.8-27b 46/48, and the local row 41/48
  with two cells cut. Gemini, Moonshot and Model Studio could not answer
  (HTTP 402, 429 and 403) and carry no behavioral score. The pack, its
  prompts and its assertions are unchanged.

### Fixed

- The MCP server's `serverInfo.version` names the wheel's version; it was
  the empty string the SDK defaults to.
- The differential harness's JSON-RPC replay closed the server's stdin
  before draining it, which raised inside `communicate()`; the path had
  never run, its two cases skipped by verb since R0.
- The record verb's spool read a record per line boundary
  (`str.splitlines`) while writing texts raw, so a prompt holding
  U+2028, U+2029 or U+0085 split one record into several and every later
  Stop of that session failed until the file was removed by hand. Both
  doors read one record per newline.
- Two `--mount` tokens at one path are refused at exit 2, `mount paths
  must be unique`, by every argv entry that takes mounts (`neosian
  memory`, `mcp`, `record`, `serve`). The shell used to build the store
  and then raise a bare `ValueError`.
- The differential corpus named its mounts `path=/user` and
  `path=/project`, tokens the mount grammar refuses at exit 2, so its
  memory and MCP cases would have compared two identical refusals. They
  name `user` and `project` now.
- The OpenCode plugin loads on OpenCode 2 (2.0.25 verified). OpenCode 2's
  plugin API is one default definition (`id`, `setup`) whose setup
  registers hooks, and its loader refuses the 1.x named export, so under
  OpenCode 2 the plugin an earlier release wrote recorded nothing (the
  log says `failed to load plugin`). The rewritten template maps the
  `prompt` and `execute.after` hooks and the session's execution events
  onto the verb's three payloads, carries the inbox frame as a system
  part of the turn's requests rather than a synthetic part of the user's
  message, delivers a wake as a synthetic input, and reads the
  assistant's reply from the text events. Re-run `neosian setup --write`
  (or `record install --client opencode --write`) to rewrite the file;
  OpenCode 1.x loads only the file an earlier release wrote.

## [1.9.0] - 2026-10-13

### Added

- The Rust crate `crates/neosian` (R0, the forge; DESIGN §39): the
  product doors begin a second implementation as one static binary, with
  `neosian version` and `neosian docs` answering from it byte for byte as
  the shell does on a pipe. The repository gains the Rust gates (`make
  rust-lint`, `make rust-test`), `rust-toolchain.toml` at an exact pin,
  `deny.toml`, the size gate over `.rs` and a CI job on the five targets
  the binary will ship for (ledger #348 to #352). No binary is published
  yet: the installers and channels follow at R3.
- One release pipeline (DESIGN §39.5, ledger #350): cargo-dist generates
  `release.yml` from `dist-workspace.toml`, builds the five targets with
  their archives, checksums, attestations, the shell and PowerShell
  installers, the npm package, the Homebrew formula, the MSI and the
  updater on a `v*` tag, and calls `publish-python.yml` (today's PyPI and
  GHCR jobs, verbatim) as its publish job before announcing the GitHub
  Release. A pre-release tag hosts binaries and publishes nothing.
- The differential tier and the latency gate (DESIGN §39.4, ledger #348
  and #349): `tests/differential/` replays one corpus (the memory
  grammar, the operator verbs, the hook payloads of six clients, an MCP
  session) through the Python shell and the Rust binary over copies of
  one seeded home and compares outputs and the home by parity's unit,
  both ways in the mixed-home test; `make test-differential` runs it,
  `make bench-hooks` holds the binary to its budgets (`version` 5 ms;
  UserPromptSubmit and PostToolUse 10 ms; Stop, SessionStart and the MCP
  `initialize` 50 ms, p50 of twenty warm runs). The binary answers
  `version` and `docs` today; every other case waits, skipped by name,
  for the verb.
- The `binary` installation shape (DESIGN §30, §39.6): `neosian status`
  names it for a frozen bundle, and `neosian update` prints its
  updater's line, `neosian-update`, applying nothing. The installers
  emit the verb form (`<executable> record …`, `<executable> mcp …`)
  when the executable is not a Python interpreter, and recognise a hook
  in either form as theirs.

## [1.8.0] - 2026-10-10

### Added

- The eraser (N8, DESIGN §38): `Erasable`, a protocol beside the
  conversation ABC that `FileStore`, `PostgresStore` and `RemoteStore`
  implement. `redact_turns(conversation_id, *, through=None, turns=None,
  actor=None)` blanks the selected turns of one conversation and every
  projection entry covering them, keeps each turn's number, `created_at`
  and `actor`, and answers the count matched; `turn_redactions(*,
  conversations=None, since=None, limit=50)` reads the trail newest first.
  `ConversationTurn.redacted` (additive, defaulted) marks a blanked turn,
  whose `messages` is `()`; `ConversationRedaction` is the trail row;
  `ConversationArchive.redactions` carries the trail through an export and
  import. The opt-in `ErasureContract` slice of the conversation kit pins
  it on every shipped store (ledger #342 to #347).
- `POST /v1/conversation/redact_turns` and `/v1/conversation/turn_redactions`
  at `WIRE_VERSION` 6; a turn's wire shape gains `redacted`, the archive
  `redactions`, the handshake its seventh key `erasable`. A constrained
  token's `redact_turns` is fenced by its `conversation_id`; its trail read
  is checked id by id and refused store-wide. `neosian docs wire` states
  both routes.
- `neosian redact CONVERSATION (--all | --through N | --turns N[,N...])` and
  `neosian prune --older-than <N>d|<N>h [--dry-run]`: the operator verbs
  over the primitive. `--all` erases the whole conversation and its
  `sessions/<id>` document in every scope; `prune` redacts every
  conversation whose newest turn predates the cutoff, leaves active and
  already-blanked ones alone, and `--dry-run` reports the plan. Both take
  the store selection, `--actor`, `--json` and the exit tiers; the chat
  shell asks before running either. `neosian audit --conversation ID`
  shows the erasure acts (`redacted  s1 turns 1-3`); `AuditEntry.turns`
  is the additive field.
- The pages `stores`, `cli`, `memory`, `topology` and `wire` state the
  eraser; README and `llms.txt` name the two verbs.

### Changed

- `WIRE_VERSION` is 6: a 1.7 `RemoteStore` is refused at the handshake by
  name.
- Postgres `SCHEMA_VERSION` is 4: `turns.redacted` and the `turn_redactions`
  table arrive as idempotent statements; `apply_schema()` converges an
  older schema.
- `recall_turn`, `continue_session`, the SessionStart block and every log
  line print `[redacted]` for a blanked turn, and `search_turns` never
  answers one. A reader older than 1.8.0 refuses a redacted row as an
  unsupported format, which is true.

## [1.7.0] - 2026-10-09

### Added

- `Model.CLAUDE_HAIKU_5_5` (`claude-haiku-5-5`, released 2026-10-07): 1M
  context, 128K output, images and documents, adaptive thinking at every
  effort level (provider default medium), compaction, and a forced
  `tool_choice` accepted (the Claude 5.5 exception); retirement floor
  2027-10-07. It joins the bound-thinking set and the measured Anthropic rows.
- `ModelSelector.CLAUDE_HAIKU_DEFAULT` / `CLAUDE_HAIKU_LATEST`
  (`anthropic:haiku:default|latest`), both Haiku 5.5: a tier born whole, with
  no migration window.
- A card by prompt length: `ModelPricing.long_prompt` with
  `long_prompt_tokens` (one tier deep, never cheaper on any column) and
  `for_prompt()`, `Usage.prompt_tokens`, and `Usage.cost_micro_usd` picking
  the card per call. Haiku 5.5 carries $0.10 / $0.50 / $0.01 / $0.125 per
  MTok up to a 100,000-token prompt and $0.50 / $2.50 / $0.05 / $0.625
  beyond, both cards sealed by the fingerprint; `register_model` takes the
  same shape (ledger #335).

### Changed

- `PRICES_AS_OF` is 2026-10-08; a tiered row's fingerprint line carries its
  second card, every other row's line unchanged.
- A summed `Usage` bills on the sum's prompt length: never an undercount, an
  overcount where a tiered row's calls straddle the threshold; the cost
  ceiling and `on_llm_call` price each call exactly.
- The Haiku 5.5 row is qualified locally, not by dispatch: the catalog probe,
  the six-cell frontier suite and the link-handle cell pass, and the 48-cell
  memory board reads 45/48 (function and cli `handoff`, cli `skills`),
  recorded on the baselines page with every miss retained; the dispatched
  board rides the next release.

## [1.6.0] - 2026-10-08

### Added

- A bound on tool execution: `AgentConfig.tool_timeout_seconds` (default
  `None`, unbounded as before), `@Tool(timeout_seconds=)` per tool and
  `McpServer(..., timeout_seconds=)` per server. Past the bound the model
  receives a failed result coded `tool_timeout`, the fourth code of the
  `tool_` family, and the run continues; heartbeats run until the bound.
- Run identity and timing on the hook events: `run_id` (one per `run()`
  call), `parent_run_id` (an `Agent` inside a `@Tool`) and
  `conversation_id` (under a `Conversation`) on all four events;
  `started_at` on `LlmCallEvent` and `ToolEvent`; `LlmCallEvent.purpose`
  (`agent`, `guardrail`, `compaction`, `reflection`). The OTel exporter
  carries them as `neosian.run_id`, `neosian.parent_run_id`,
  `neosian.conversation_id` and `neosian.purpose`, and starts a span
  where its call or tool started.

### Changed

- `on_llm_call` now fires for every billed model call: the guardrail
  classifier, compaction's distillation and epoch calls and reflection
  join the agent loop's own. Summing it is the whole bill; a host that
  added `ReflectionResult.usage` or `CompactionResult.usage` by hand on
  top of the hook now counts that spend twice.
- The repository's one uv pin (the Dockerfile, the installer and both
  workflows) moves from 0.12.10 to 0.12.23.

### Fixed

- `neosian docs mcp` lists `messages` among the eight tools the server
  serves, and the README counts eleven stream events; each count had
  fallen one behind the code.

## [1.5.0] - 2026-10-04

### Added

- `neosian chat` finds a running llama-server (`127.0.0.1:8080`) or
  Ollama (`127.0.0.1:11434`), plus any base URLs in a new `[chat] local`
  list. Their models register on keyless doors (`llama-cpp`, `ollama`)
  at the window the server serves, on a zero card, and `/model` lists
  them, asking again each time it opens.

### Changed

- The resident chat agent defaults to a model a local server is running
  (llama-server's, or an Ollama model loaded in memory) before latest
  Sonnet; `--model` and `[chat] model` still come first. A local model
  needs no key.

## [1.4.0] - 2026-10-04

### Added

- Current Sonnet 5.5 and GPT-6.1 Sol rows, with updated pricing, plus
  per-tier default/latest `ModelSelector` choices (for example,
  `ModelSelector.GPT_SOL_LATEST`) and matching string selectors.
- A rolling 30-day catalog policy: visible `ModelTransitionWarning`
  notices, independently aged replacements, release-time promotion and
  removal. Explicit pins never silently redirect; recorded history stays
  readable. This explicitly revises model membership's lifecycle promise;
  library interfaces and the state-process wire retain their guarantees.
- `ReasoningEffort.XHIGH` and explicit `NONE`, validated against model
  capabilities; registration can declare support. Python `None` still
  leaves effort to the provider. Existing MAX downgrades remain.

### Changed

- The resident chat agent defaults to latest Sonnet, regardless of which
  other provider keys are present. Flags, saved choices and `/model`
  override it; library provider defaults remain on the migration window.
- Current Claude requests ask for summarized adaptive thinking and drop
  prefix-incompatible signed blocks through the binding-controls beta,
  combined with the existing compaction beta when requested. Sonnet 5.5
  refuses forced tool choice before a provider request.
- Anthropic SDK minimum is 1.8.0. GPT-6.1 Sol cache reads cost $0.10/MTok.

### Deprecated

- Sonnet 5, GPT-6 Sol and GPT-5.1 remain supported for the full 30-day
  window starting at publication of this release. Default promotion and
  predecessor removal become eligible in the first release on or after
  2026-11-03 UTC; an installed package never switches by date.

### Qualification

- Local live catalog, effort and replay checks passed for Claude and OpenAI.
  The new memory boards measured Sonnet 5.5 at 46/48 and GPT-6.1 Sol at
  41/48; behavioral failures are preserved in the baselines page. This
  release uses those local live measurements and the green keyless CI;
  a full external CI dispatch remains follow-up work.
  See `docs/MODEL_AUDIT.md` for qualification details and the final audit
  of other providers.

## [1.3.0] - 2026-10-03

### Added

- The chat session is a full-screen terminal app: `neosian chat`, bare
  `neosian` and `playground` on a terminal stream the reply as Markdown,
  show a tool call as one line with a one-line result until it is expanded
  (a click, or ctrl+o for all), interrupt a turn on esc and leave the
  `--resume` line behind. A PROMPT, a pipe and `--json` are unchanged.
- Keyboard access to individual tool calls: tab and shift+tab move focus,
  enter or space folds the focused call, and esc returns to the prompt.
  The focus border remains visible without color; mouse folding preserves
  prompt focus. Escape still interrupts a running turn.
- The resident agent runs the shell's verbs through one `neosian` tool: a
  form that only reads runs at once; one that changes state waits for the
  user's `y` in the session and is declined in a one-shot turn; sessions,
  servers and the hook door are refused, and a key never passes through
  the model.
- Seven session commands: `/help`, `/configure` (an API key typed masked,
  stored as `configure --key -` stores it, never shown to the model),
  `/model`, `/resume`, `/new`, `/compact` and `/exit`, offered as a menu
  that narrows as you type (tab completes, enter runs). A resumed
  conversation draws its last ten turns again. `/model` changes only the
  current session and preserves the configured default.

### Changed

- `textual` joins the base install (pure Python); the line-at-a-time
  session loop it replaces is gone.

## [1.2.0] - 2026-10-03

### Added

- Setup client checklist, `--yes` for unattended all-client writes, and
  invocation-only `--at CLIENT=DIR` overrides on setup/status with searched
  directory reporting. Explicit `--client` selections remain noninteractive.

- Durable `messages` over MCP, Python and the CLI: scoped/session inboxes,
  history annotations, explicit acknowledgment, fenced claims and reminders
  that can be snoozed on the same ID with preserved findings.
- Optional Conversation mailbox delivery, client context hooks and attached
  Pi/OpenCode wake receivers. The messaging page records delivery guarantees;
  live model wake delivery remains unverified.
- Pi 1.0.1+ as a client in both installers, setup and status: native MCP,
  a session-recording extension, startup context and cross-client handoff.
  User and project registrations honor `PI_CODING_AGENT_DIR`; recording
  includes nested MCP calls and waits for final settlement after retries.

### Changed

- Unattended `setup --write`, including JSON mode, now requires `--yes` or
  explicit clients. Print mode and JSON never prompt; choices are not saved.
- FileStore coordinates upgraded local processes using a private root lock
  and now advertises cross-worker optimistic concurrency. Restart all writers
  together; the lock does not coordinate old implementations or network filesystems.
- Session-start memory instructions require `continue_session` when
  resuming earlier work, even when the summary already contains the answer.
  Pi receives those instructions through its extension's bounded section.

- The shell uses consistent terminal sections, tables and narrow-screen
  records for status and operator reports, with shared chat and evaluation
  formatting. `NO_COLOR` now removes color while retaining terminal layout;
  piped output and JSON envelopes keep their existing formats. Status shows
  MCP overrides and the last session's document path. Terminal help no
  longer enters JSON report parsing, and partial setup and maintenance
  reports remain visible at exit 1.

- Record the first twelve-scenario external memory baseline, dispatch #22,
  including handoff results, provider access failures and response wording
  limitations. The measured scores are unchanged.

### Fixed

- Messaging commands derive the current project's user/project mounts when
  no scope or mount is supplied. Bare `neosian messages list` works against
  the home, and an untargeted send uses the current project.

## [1.1.1] - 2026-10-03

### Fixed

- Release packaging follows the README's move to `docs/`: the container
  copies it at the metadata path, and the source archive checks require
  that file while still excluding every other repository docs file and
  the planning surface. The archive listing is read whole before checking
  it, avoiding a broken pipe on the license check. These packaging checks
  stopped 1.1.0 before publication; 1.1.1 carries its handoff changes below.

## [1.1.0] - 2026-10-03

### Added

- The handoff: a session another agent continues (DESIGN §33). On arrival
  one call, `continue_session(conversation=None)`, delivers a recorded
  conversation whole within a budget (every user prompt and final answer
  verbatim, tool rounds one line each, older turns as log lines) and marks
  its handoff note picked up; on departure `handoff(note)` writes the
  note, one baton per scope at `/project/handoff`, shown in full at the
  next session start until a session picks it up and never deleted. Both
  tools stand on the MCP server (the sixth and seventh of the state set)
  and on a `Conversation` with a writable `/project` mount. A handoff is
  declared, never assumed: a session that calls neither is a new session.
- Lineage: a sessions document carries `- continues: <id>` for every
  session its turns continued, read back from the record itself;
  `neosian audit` shows it on the document's row (`continues <id>`, the
  `continues` list in `--json`; `AuditEntry.continues`, additive).
- The wheel's own `handoff` skill (`assets/skills/handoff.md`), served by
  the MCP server as a prompt beside the mounts' skills: a slash command
  in the clients that render prompts.
- The shipped memory pack gains its twelfth scenario, `handoff`: a note
  written, a recorded session landed after it, continued in one call
  with a long result's middle recalled by its call, and a fresh session
  that sees no note; 48 cells keyless on the four transports, the pack's
  fingerprint re-pinned (`neosian docs baselines`).
- `neosian continue [CONVERSATION] [--scope S] [--json]`, the shell twin:
  prints what `continue_session` would deliver from a scope (this
  directory's project scope by default), as a read: the note stays
  pending and no lineage is written. `python -m neosian.continuation` is
  its PATH-free form.

### Changed

- Session start reaches every client once, under its ceiling. The MCP
  server's instructions carry the write discipline alone for a client
  whose `SessionStart` hook prints the index (Claude Code, Codex, Cursor,
  Muse Code: the doubled index is gone), and the index, the pending
  handoff note and "where we left off" for a client with no start hook
  (OpenCode, Claude Desktop), which OpenCode shows whole. The hook's
  block is bounded per client (Claude Code 10,000 chars, Codex 2,500
  tokens, Muse 16 KiB) and counted exactly, frames and fold lines
  included. Cursor's hooks gain `afterMCPExecution`, the event its MCP
  tool calls fire.
- `neosian setup --write` and `neosian mcp install --client opencode` no
  longer refuse an `opencode.jsonc`: one holding plain JSON is the file
  written; beside a commented one the entry lands in `opencode.json`,
  which OpenCode merges with it, and the report says so. `setup` prints
  the one act a client still asks of the user (Codex reviews a new hook
  once in `/hooks`) as a `note` line, and `status` says the one-writer
  note once per root rather than once per client.
- A foreign agent's tool results are recorded whole up to 1 MiB each, the
  head and tail kept above that with a marker naming the omitted count,
  instead of cut to a 4096-character head. `recall_turn` shows each result's
  head and tail at 4096 characters and takes `call=<tool_call_id>`, as the
  marker names it, to read one result whole, on the Conversation and on the
  MCP server alike.

## [1.0.3] - 2026-10-01

### Security

- Require PyJWT >= 2.15.0, which fixes
  [GHSA-42vr-xj54-vc7v](https://github.com/advisories/GHSA-42vr-xj54-vc7v)
  (CVE-2026-101918), an unauthenticated RecursionError in the
  pre-verification payload parse, and update the lockfile. The advisory
  landed between the 1.0.2 tag and its publication; the release's own
  audit stopped that run before any artifact was built, so nothing at
  1.0.2 reached PyPI or GHCR. The v1.0.2 tag stays as cut; 1.0.3 is the
  release that carries 1.0.2's changes below.

## [1.0.2] - 2026-10-01

### Changed

- The reading order leads with the state layer. `neosian docs` lists
  quickstart, memory, skills, stores, agents, cli, mcp, interop, agent,
  tools, local, topology, wire, baselines; the quickstart opens on the
  agent you already use before the keyless Agent; llms.txt and the README
  follow, with the README's two doors swapped so "Give your agent state"
  comes first.
- The four README recordings render in a real terminal: the Calm-Dark
  profile, JetBrainsMono Nerd Font and a trimmed starship prompt kept
  beside the tapes (`branding/readme/starship.toml`), each clip ending on
  a rendered verb (`neosian audit`, `neosian search`, `neosian memory
  view`). `neosian setup` runs off-frame. `make readme-media` prints a
  failed tape's logs instead of leaving an empty screen.
- On a terminal, `neosian audit` and `neosian search` show times to the
  minute and a session id as its first eight hex digits, and fold a long
  cell instead of cutting it to an ellipsis. `--json` output is
  unchanged.

## [1.0.1] - 2026-09-29

### Security

- Require PyJWT >= 2.14.0, including when installed through MCP, and
  update the appliance lockfile. This excludes versions affected by
  [GHSA-w6j9-cwv2-h6wq](https://github.com/advisories/GHSA-w6j9-cwv2-h6wq),
  where a malformed RSA JWK can abort parsing of an entire JWK set.
  The dependency audit reported the advisory during the 1.0.0 ship.
  Its wheel and sdist had reached PyPI when publication was cancelled;
  the container manifest was not published. Use 1.0.1 for both installs
  and the state-process image. The v1.0.0 declaration tag is unchanged.
- Release publication now waits for its own dependency audit, so an
  advisory cannot be bypassed by CI and Release running independently.

## [1.0.0] - 2026-09-29

### Changed

- The v1.0.0 stability promise is declared: `Agent`, `Conversation`,
  `MemoryStore`, and `neosian.evaluation`, the ecosystem seams, and the
  state process's HTTP wire are stable under SemVer. Breaking changes
  require a major version; error codes remain append-only. Model IDs
  follow their documented provider lifecycles.
- Package metadata now declares Production/Stable. Install examples and
  the installer pin v1.0.0; the newest 1.x release is the supported line.
- The published baselines include September 28 dispatch #21, with every
  catalog probe passing and behavioral failures recorded as measured.
  The declaration changes no runtime API or wire version.

## [1.0.0rc21] - 2026-09-27

### Added

- Two README hero recordings: Claude Code records a project fact and Codex
  recalls it from the same store; Claude Code writes a project memory and
  `neosian memory view` renders the saved markdown.
- `make readme-media` renders all four GIF and MP4 pairs from their VHS
  tapes using this checkout, isolated temporary homes and caller-supplied
  API keys. Recorded content and the under-15-second limit are checked
  before replacing the assets.

### Changed

- The docs live at https://neosian.com/docs and `llms.txt` at
  https://neosian.com/llms.txt: one domain (NC11, ledger #300).
  `project.urls` Documentation, the README badge and `llms.txt` point
  there; `docs.neosian.com/*` is a permanent redirect to the same path
  under `/docs`.

### Fixed

- Codex's session-start hook receives its context in a valid JSON hook
  response. Codex interprets the memory frame's leading `[` as JSON and
  rejected the previous plain-text output, losing the recalled context.

## [1.0.0rc20] - 2026-09-27

### Added

- `search_history(query, conversation=None, limit=10)`: the search tool
  (N5, ledger #298, DESIGN §32). On a `Conversation` it registers with
  `recall_turn` as a pair (from the first send when a mount at
  `/project` exists, else at the first compaction or with views;
  `CompactionConfig.recall_tool=False` removes both, ledger #299) and
  reaches this conversation, its views and the project's listed
  sessions, never the whole store; on the MCP server it is the state
  set's fifth tool, store-wide with `conversation` narrowing. A hit is
  `[<id> #<turn>] <stamp> <actor>` and a snippet around the match,
  newest first, at most 50, and the footer names the `recall_turn` call
  that re-reads it. `create_search_history_tool` on
  `neosian.conversation` beside `create_recall_turn_tool`.
- `neosian search TERMS... [--conversation ID]... [--limit N] [--json]`
  (and `python -m neosian.search`): the turns holding every term,
  newest first, across every conversation the store holds, identical on
  a root, Postgres or the state process; a table on a terminal.
- A `Conversation` with a writable mount at `/project` writes its own
  `sessions/<conversation_id>` document after each persisted turn
  (agent `neosian`, by `<actor>#<turn>`; a failing store is logged,
  never raised), so a project's `sessions/` lists foreign and neosian
  sessions alike and "where we left off" sees both (ledger #294).
- The memory pack's eleventh scenario, `old-turn-search`: a fact that
  lives only in an old, unfiled turn, found by content on every
  transport; 44 cells keyless.
- `ConversationStore.search_turns(query, *, conversations=None, limit=50)`,
  the sixth abstract method (N5, ledger #297): the turns whose searchable
  text holds every whitespace-split term as a case-insensitive
  substring, newest first, at most `limit`; `conversations=None` is the
  whole store, a sequence narrows. Every shipped store implements it
  (FileStore scans, PostgresStore's schema generation 3 adds a
  `search_text` column written at append and at restore, `RemoteStore`
  is one POST), and both conformance kits pin it (`SearchContract`,
  exported from `neosian.conversation.testing`).
- `POST /v1/conversation/search_turns` at `WIRE_VERSION` 5; a
  constrained token's `conversations` list is checked id by id and a
  search naming no list is refused as the whole store. `neosian docs
  wire` states the route; `neosian docs stores` the semantics.
- `turn_text`, `parse_query` and `match_terms` on `neosian.conversation`:
  the one search rule a host store applies.
- `examples/sqlite_store.py` searches the same column and converges a
  generation-1 file on open.

### Changed

- `recall_turn` inside a `Conversation` reaches the project's listed
  sessions as well as its views (ledger #138 amended), read live per
  call; the corrective reminder lists at most twelve ids.
- The prompt footers (`compaction.log_footer`, `context.view_footer`,
  `context.start_footer`) name `search_history` beside `recall_turn`.
- The Postgres schema generation is 3; a turn written before it holds no
  search text and never matches until an export and import re-renders it.

## [1.0.0rc19] - 2026-09-26

### Added

- `Model.GPT_6_SOL` (`gpt-6-sol`, the OpenAI default and measured row),
  `Model.GPT_6_LUNA` (`gpt-6-luna`) and `Model.CLAUDE_OPUS_5_5`
  (`claude-opus-5-5`, on the catalog probe), each with its sealed card
  from the providers' pages of 2026-09-26 (NW4, ledger #290, #291).
- `ModelSpec.supports_forced_tool_choice` (and the `Model` /
  `RegisteredModel` property): `False` on Opus 5.5 and Fable 5.1, which
  answer `tool_choice` `any` / `tool` with a 400. A forced choice on
  such a main model is refused before any call
  (`UnsupportedParameterError`); a fallback ladder skips such a rung
  when the run forces a call (#292).
- OpenAI's cache writes are their own token class: both wires read
  `cache_write_tokens` out of the input count, and every GPT-6 row's
  card carries the 1.25× write rate, so a write is never billed at the
  input rate (ECOSYSTEM §4).

### Changed

- `DEFAULT_MODELS[Provider.OPENAI]` is `Model.GPT_6_SOL`; the measured
  OpenAI row moves with it. `PRICES_AS_OF` is 2026-09-26.
- The call made once `max_tool_iterations` is spent no longer forces the
  synthetic `final_response` tool: it sends no tools, so the schema rides
  the wire itself there (#225's own rule), and a typed run returns its
  type on every row.
- The Anthropic client refuses an explicit `temperature` on every row
  (Claude 4.7 and later reject a non-default sampling parameter; SDK 1.x
  dropped the keyword), not only on Opus 5.

### Removed

- `Model.GPT_5_6_SOL`, `GPT_5_6_TERRA`, `GPT_5_6_LUNA` (off OpenAI's
  lineup page; alias ids with no snapshot) and `Model.CLAUDE_OPUS_5`
  (legacy at Anthropic), ahead of any provider date, while the removal is
  free (ledger #210's rule). `register_model` remains the door for anyone
  still on them.

### Fixed

- The OpenCode record plugin kept every MCP tool result, neosian's own
  memory calls included, as an empty string: OpenCode hands a plugin an
  MCP tool's raw result, not the `output` a native tool carries. The
  plugin now records its text blocks. Re-run `neosian setup --write`
  (or `neosian record install --client opencode --write`) to pick it up.

## [1.0.0rc18] - 2026-09-24

### Added

- `tool_definition(tool)`: the definition any decorated tool sends to the
  model (name, description, JSON Schema), as a copy the caller owns, so a
  neosian tool can be hosted under another framework; the tool itself is
  the executor and `ToolResult.to_json()` the string to hand back.
- `neosian docs interop`: neosian memory under a pydantic-ai or OpenAI
  Agents SDK agent through that definition, the MCP form for any
  language, and the data-ownership story. `examples/interop_pydantic_ai.py`
  and `examples/interop_openai_agents.py` are the runnable forms, driven
  keylessly in the unit tier by each framework's own scripted model; the
  two frameworks join the `examples` dependency group, never the wheel.
- `neosian docs stores`: the certification story. The two storage ABCs
  and their constraints in plain words, the shipped conformance kits as
  the standard (`MemoryStoreContract` 42 tests, `ConversationStoreContract`
  29; their docstrings said "~25" and "~26"), what certified means, and
  the certified-stores table. `examples/sqlite_store.py` is the worked
  third substrate: one SQLite file passing both kits in the unit tier
  with nothing skipped, community custody, never in the wheel.

## [1.0.0rc17] - 2026-09-23

### Added

- Keyless doors: `OpenAICompatible(api_key_env=None)` declares an endpoint
  that signs nothing (a local llama-server or Ollama). The router hands
  the SDK a placeholder and reads no environment variable, so no key of
  yours reaches a local server; such a door must name its `base_url`.
  Guardrails on it need no key; `configure` and `status` list no row for
  it; an agent file on one opens `neosian chat --agent` with nothing set.
- `neosian docs local`: the llama.cpp and Ollama recipes on the door, the
  zero card (a card priced at zero, never unpriced), the measured local
  row. `examples/local_agent.py` is the runnable form.
- The `local` external lane (`make test-external provider=local`,
  `NEOSIAN_TEST_LOCAL_URL`, `scripts/local_server.sh`): Gemma 4 E4B on a
  llama-server measured on the shipped pack, a candidate by construction.

## [1.0.0rc16] - 2026-09-23

### Removed

- The four empty alias extras `cli`, `mcp`, `otel` and `server`, kept
  since 1.0.0rc3 so pinned lines would still resolve (ledger #206's one
  release). **Migrating:** `uv add "neosian[cli]==…"` becomes `uv add
  "neosian==…"`; `[postgres]` and its alias `[all]` are unchanged. A
  resolver treats an extra a package does not provide as a warning, never
  an error, so an old line still installs the package.

## [1.0.0rc15] - 2026-09-23

### Changed

- `neosian playground AGENT_FILE` runs the file under chat's run tier
  (ledger #279; DESIGN §14.6): `--model M` beside `--menu` (never both;
  the menu needs a terminal), piped stdin runs one turn and prints the
  answer, `--json` prints the envelope `neosian chat` prints, `--resume
  ID` as before, and an interrupt exits 130. The file runs as written:
  `neosian chat --agent FILE` is the path that adds the `docs` tool.
- `neosian chat` and `neosian playground` refuse `--json` when there is
  no turn to answer (exit 2): `--json` prints one object, which a
  session cannot keep. An agent file that fails to load exits 1 (it was
  2 under `chat --agent`).
- **A suite's paths resolve beside the suite file** (ledger #281):
  `agent:` and each variant's `prompt:` are read relative to the YAML
  file, so `neosian eval` runs a suite from any directory. **Migrating:**
  a suite that named its files relative to the working directory names
  them relative to itself (the three example suites moved). The memory
  pack's fingerprint re-pinned for its `agent:` line, nothing a model
  sees having changed.
- A suite that lists one model twice, in any spelling, is refused at
  load: the second column only mirrored the first.
- A suite value JSON cannot hold (an unquoted YAML date, a set, a
  non-string key) is refused at load with the fix, in a matcher literal
  or a scripted call's arguments: it could never match a JSON argument,
  and the artifact no longer rewrites what it cannot hold into a string.
- `neosian eval` draws its live progress tree only on a terminal
  without `NO_COLOR`, never under a pipe or `--json`.
- The examples read keys from the environment only (ledger #280): five
  private copies of a `config.toml` reader are gone, and each example's
  Usage names the key it needs. `neosian configure` stores keys for the
  shell's verbs.

### Added

- `[[chat.mcp]]` tables in `<home>/config.toml`: MCP servers `neosian
  chat` opens for a turn or a session and adds as tools, each mirroring
  `McpServer` (`name`, then `command`/`args`/`env` or `url`/`headers`,
  an optional `prefix`; literal values, the file being 0600). A
  malformed table is grammar (exit 2, nothing spawned); a server that
  cannot be reached exits 1 naming it; a tool named like one chat
  already has (`docs`, `memory`, the skills pair, `recall_turn`) is
  refused until the table sets `prefix`. `playground` runs the agent
  file as written; `chat --agent FILE` adds the servers. The session
  banner names each server and its tool count (ledger #282; DESIGN
  §30.2).
- `neosian eval --output DIR`: the directory the artifact lands in
  (`.neosian/evals` by default).

### Removed

- `neosian playground --arena` and its saved-session JSON. Comparing
  models side by side is `neosian eval`'s `models:` axis, which scores
  every cell and writes an artifact.

### Fixed

- A streamed session names the call each tool result and progress line
  belongs to, so parallel calls that finish out of order read right.
- A shipped OpenAI or Anthropic model with no key is refused before its
  SDK is built, `MissingAPIKeyError` naming the variable, as a door
  row's already was (DESIGN §19). An empty key used to reach the SDK and
  fail at the first call, OpenAI's over the network.

## [1.0.0rc14] - 2026-09-22

### Changed

- **A machine is registered once.** `neosian setup --write`, `neosian mcp
  install` and `neosian record install` now write each client's own
  user-level config by default (`--level user`): Claude Code's
  `~/.claude/settings.json` and user-scope MCP, Codex's `~/.codex`,
  OpenCode's config directory. The line names the store and no mount,
  and each session derives its layout where it runs, so every project
  gets its own `proj:` scope with no file of its own and a new project
  needs nothing. `--level project` keeps the former shape: this
  directory's files, its layout written into the line (ledger #265;
  DESIGN §22.6). **Migrating:** clients merge their hook sources, so a
  project that still carries hooks from an earlier install would record
  each span twice beside the user-level ones. `neosian status` there
  reports `level both` with the fix: run `neosian setup --write` in that
  project, which removes the project's entry (ours only).
- `neosian setup --write` runs the client's own CLI for a file that CLI
  owns (`claude mcp add-json --scope user`, `codex mcp add`) when the
  binary is on PATH, and prints the line and exits 1 otherwise; Codex's
  MCP half is no longer a standing refusal (ledger #267).
- `neosian status` reports each client's level (`user`, `project`,
  `both`) and names hooks installed at both levels; its one-writer note
  names `neosian setup --url URL --write`.

### Added

- Cursor (`--client cursor`) in the recorder, `setup` and `status`:
  native version-1 hooks, workspace-derived project scopes, `cursor`
  actors and JSON startup context. Completed turns wait for both stop
  and response events, independent of arrival order; a per-session spool
  lock prevents concurrent hooks from landing the same span twice. Imported
  Claude recorder invocations are ignored when marked as Cursor. The supported
  walkthrough is the interactive CLI; this version's `--print` mode omits
  essential recording events. JSON slash escaping preserves daemon URLs
  through Cursor's hook configuration reader. MCP credential variables
  are forwarded by `${env:NAME}` reference through its cleared child
  environment.

- Muse Code (`--client muse-code`) in both installers, `setup` and
  `status`: user settings and trusted project files, `muse-code` actors,
  and startup context bounded to Muse's stdout limit. `XDG_CONFIG_HOME`
  locates its configuration. Remote/Postgres credentials stay environment
  references; their hooks use a user-level managed file, with foreign
  managed pointers refused. Shared project MCP entries survive a Muse
  user install; `mcp_shadowed_by` reports their override. Muse hook
  previews expose a `files` change map, and `setup` preflights both halves.

- `--level user|project` on `setup` and both installers; `--root` and
  `--url` on `setup`, forwarded to both installers: `neosian setup --url
  URL --write` moves every client on the machine to the state process in
  one run, the one-writer rule's answer for many projects on one home
  (ledger #266). `neosian docs topology` states what two projects on one
  home share and what a same-document race costs.
- `neosian record --project DIR`: the directory whose layout is the
  default. Claude Code's once-per-machine hook line passes
  `"$CLAUDE_PROJECT_DIR"`, since a hook's working directory moves with the
  agent's `cd`.
- `CLAUDE_CONFIG_DIR` is honoured like `CODEX_HOME` and
  `OPENCODE_CONFIG_DIR`.
- `neosian configure --env NAME --key -` (and `--delete --env NAME`)
  stores a key for a door by the env var it lives in: one the shell
  cannot list because an agent file registers it. `--list` shows such a
  key as a row by its env name.

### Fixed

- `mcp install` for Codex, Cursor and Claude Desktop writes one file for
  every project, yet carried the scope of whichever directory the
  installer ran in. A user-level entry carries no derived mount.
- `neosian record` and `neosian mcp` no longer refuse a directory with no
  name to derive a project from; they serve `/user` alone. A hook's exit
  2 blocks the prompt in Claude Code, and a desktop client spawns the
  server at `/`.
- `mcp install --client opencode --write` beside an `opencode.jsonc`
  created a second config; it is refused, as the docs always said.
- `setup` printed `refused: usage` for a grammar-tier refusal; it prints
  the message.
- `neosian chat` with only a shipped door's key (`XAI_API_KEY`,
  `GEMINI_API_KEY`, `MOONSHOT_API_KEY`, `DASHSCOPE_API_KEY`) exited 1 with
  "no provider key found", although `configure` stored the key and
  `status` listed it. It opens on that door's first model.
- A key stored for a door that an agent or eval file registers was never
  exported: the shell loaded keys by its table before that file ran. The
  loader exports every stored key.

## [1.0.0rc13] - 2026-09-18

### Added

- **`neosian docs wire`**: the state process's HTTP contract as a shipped
  page, for a client in any language: the handshake's six keys, the
  eighteen `/v1/` routes with their request and response keys, the error
  envelope and its two wire-local codes, the 401 and 403 shapes, paging,
  the body ceiling, the JSON shapes including the message object, and
  `WIRE_VERSION`'s history. Every literal on the page is pinned by tests
  that drive the server with raw JSON and never through `RemoteStore`
  (ledger #263, #264; DESIGN §18.8).

### Fixed

- A token carrying an allowance was admitted to `store/restore_scope`
  and `store/restore_conversation` when the archive named a scope or
  conversation inside its prefix, although the documented rule refuses a
  constrained token all four `store/*` routes (they restore verbatim
  under the archive's own actors). Both now answer 403 `forbidden`, as
  `store/scopes` and `store/conversations` already did.
- Nested parameters are typed at the door like top-level ones: a
  projection entry's `turn`, `kind` and `text` must be the right type and
  `span` an integer or absent (a `null` reads as absent), and a tool
  call's `id` and `name` must be strings and its `arguments` an object.
  Each mis-typed field is now 400 `value_error` naming it; before, a
  `span: null` or `turn: "1"` was a bare 500 and a tool call whose
  `arguments` arrived as a JSON string was stored as one.
  `message_from_json` raises `ValueError` on the same inputs.
  `WIRE_VERSION` stays 4: a narrowing, never a shape change.

### Changed

- README's Stability names the eighteen `/v1/` routes; the four docstrings
  and the baselines page that still said twelve or fourteen say eighteen.

## [1.0.0rc12] - 2026-09-16

### Added

- `Model.QWEN_3_8_MAX` (`qwen3.8-max`): Alibaba Model Studio's model
  ships as a door row through `DASHSCOPE_API_KEY` (the Singapore token
  plan), $2/$6 per MTok with no sealed cache rate (the console alone
  publishes it); its reasoning is echoed in tool loops and thinking is
  on only when a `reasoning_effort` is asked. Shipped after three boards
  (ledger #259, #260).

### Removed

- The DeepSeek candidate lane (`deepseek-flash`, `DEEPSEEK_API_KEY`,
  `external_deepseek`): its third board repeated the over-writing class
  on every column, the exit #259 named (ledger #261). Registering the
  model through `OpenAICompatible` keeps working; the door's knobs it
  earned stay.

## [1.0.0rc11] - 2026-09-16

### Added

- **`OpenAICompatible(wire="chat" | "responses")`.** A door names the
  endpoint it speaks. `"chat"` is Chat Completions, the default and what
  most compatible endpoints serve; `"responses"` is the Responses API,
  run stateless: `store: false` on every request, the model's encrypted
  reasoning items carried on `Message.extra["openai"]` and replayed on
  the next call, so reasoning stays inside a tool loop with nothing
  stored at the provider. The fields that name Chat Completions' own
  (`reasoning_field`, `echo_reasoning`, `reasoning_format`,
  `json_mode="json_object"`, `thinking_switch`) are refused on it
  (DESIGN §31.5, ledger #251, #252, #255, #257).
- **`OpenAICompatible(thinking_switch=...)`.** The endpoint's boolean
  thinking parameter (Model Studio's `enable_thinking`), sent in the
  body as on when a `reasoning_effort` was asked and off when none was
  (ledger #254, #258).
- `Model.GPT_6_ASTRA` (`gpt-6-astra`): OpenAI's recommended model, $10/$50
  per MTok, cache read $1.00, 1,050,000 in / 128,000 out, `max` effort;
  it rides the catalog probe while `gpt-5.6-sol` stays the default and
  measured row. `PRICES_AS_OF` is 2026-09-16 (ledger #256).

### Changed

- OpenAI's rows and the xAI door speak the Responses API, the wire each
  provider recommends. Structured output rides `text.format`,
  `tool_choice` its four modes and `parallel_tool_calls`; a reasoning
  summary is requested and lands on `Message.reasoning`. The Chat
  Completions doors send byte-identical requests, plus the switch where
  one is declared (ledger #250).

### Removed

- `ModelSpec.tools_without_reasoning`, rc10's stopgap: the GPT-5.6 rows
  call tools with reasoning at any effort again, over Responses.

## [1.0.0rc10] - 2026-09-15

### Fixed

- A tool-using agent on `gpt-5.6-sol`, `gpt-5.6-terra` or `gpt-5.6-luna`
  no longer fails with a 400. OpenAI's Chat Completions calls tools on
  GPT-5.4 and later only at `reasoning_effort="none"`, so those rows now
  send `none` beside tools; an effort set explicitly with tools raises
  `UnsupportedParameterError` naming the model. Calls without tools
  keep their effort. `ModelSpec.tools_without_reasoning` carries the
  fact. The Responses wire, which keeps reasoning inside tool loops, is
  the next phase.

## [1.0.0rc9] - 2026-09-15

### Added

- `Model.KIMI_K3` (`kimi-k3`): Moonshot's model ships as a door row
  through `MOONSHOT_API_KEY`. It always reasons and its reasoning is
  echoed back in tool loops. The card is $3/$15 per MTok, cache read
  $0.30; `PRICES_AS_OF` is 2026-09-15.

### Removed

- `Model.CLAUDE_HAIKU_4_5`: its alarm fired on 2026-09-15, 30 days
  before Anthropic's retirement floor of 2026-10-15, and it leaves now
  rather than wait for the floor. `Model.CLAUDE_SONNET_5` is the smallest
  Claude row. A retired id leaves in the next release after its
  provider's date (README, Stability).

## [1.0.0rc8] - 2026-09-13

### Added

- **`Pageable` reads the four memory listings a page at a time.** A
  protocol beside the ABCs, in the `Portable` shape: `list_documents_page`,
  `versions_page`, `history_page` and `redactions_page` each return
  `Page(items, next_cursor)`, and the pages concatenated equal the
  listing. The cursor is an opaque string the store mints over the
  listing's own order, so a write between two pages neither repeats nor
  skips a row. FileStore, PostgresStore and RemoteStore implement it; a
  host store pays nothing. `Page` and `Pageable` are exported from
  `neosian` and `neosian.memory` (DESIGN §8, ledger #244).
- **A token can say what it reaches, not only who it is.** An actor in
  `NEOSIAN_SERVE_TOKEN` may carry an allowance —
  `client:alice@user:alice+alice-=tok` fences memory scopes to the prefix
  `user:alice` and conversation ids to `alice-`. Both are literal text,
  matched with `startswith`; neither is interpreted, so an operator who
  wants a segment boundary writes `user:alice/`. An allowance is an
  allowlist: naming scopes and not ids reaches no conversation, and a
  constrained token is refused `/mcp` and the four `store/*` routes.
  Refusals are 403 in the §18 envelope under `forbidden`. **A token with
  no allowance behaves exactly as before** (DESIGN §18.4, ledger #234).
- **`neosian.memory.testing` exports `LedgerContract` and
  `ConcurrencyContract`** beside `MemoryStoreContract`, so a host can
  name the slices it inherits (ledger #232).

### Changed

- **`expected_version` is checked by every store.** A mismatch raises
  `MemoryConflictError` with reason `version_mismatch`, and an
  `expected_version` on an absent document raises `document_absent`, on
  every substrate. `supports_optimistic_concurrency` now declares only
  whether that check is race-safe *across workers* — not whether it
  happens. All three shipped stores already behaved this way; a host
  store that drops the keyword now fails the conformance kit, which
  previously passed it (ledger #232, ECOSYSTEM §10).
- **A tool-call retry fires on a code, never on a word.** The
  OpenAI-compatible doors re-sample only a 400 coded `invalid_tool_call`
  or `tool_use_failed`; a 400 whose message merely names a tool or a
  function (a schema error, a tool called `search_functions`) is raised
  at once as the `ProviderError` it is, instead of being re-sent twice
  and hidden behind `ToolCallGenerationError`. The Anthropic client no
  longer retries at all: it has no coded generation failure, so its
  retry only ever repeated a bad request (ledger #236).
- **Every listing crosses the wire a page at a time, and `WIRE_VERSION` is
  4.** The four memory listings and a conversation's turns and
  projections answer at most 500 rows per response and name what to send
  back (`next_cursor` for memory, `next_after` for a conversation). A
  request with `limit` of 500 or less gets exactly the answer it got
  before. `RemoteStore` follows the pages, so its callers see the same
  tuple as ever, and neither end builds a long listing whole. The
  handshake refuses a client and server one version apart, so upgrade
  both ends together. The capabilities answer gains `pageable`. A host
  store served with `build_app` that does not implement `Pageable`
  answers its listings whole, as before, and refuses a page or a cursor
  by name; `neosian docs topology` says what that costs (ledger #235,
  #245, #246).
- **FileStore refuses a case collision instead of merging.** On a
  case-folding filesystem (APFS, NTFS) `user:A` and `user:a` shared one
  directory and one version counter. A write to the folded name now
  raises `MemoryConflictError` with the appended reason `case_collision`.
  The scope grammar is unchanged and the on-disk layout has not moved
  (ledger #231, ECOSYSTEM §2).
- **FileStore's three whole-scope reads run off the event loop.**
  `list_documents`, `redact` and `history` move to a worker thread, so a
  large scope no longer stalls `neosian serve`'s loop for every other
  request. Single-file reads and writes are unchanged (ledger #233).
- **The Anthropic door runs on SDK 1.x.** The `anthropic` cap moves from
  `<1` to `<2`; the floor stays 0.122.0. SDK 1.0 dropped `temperature`
  from `messages.stream()`, so an explicit temperature now travels in
  `extra_body`: the same request body on either SDK line.
- **The image runs on Python 3.14.** Both `Dockerfile` stages move from
  `python:3.13-slim` to `3.14-slim`, digest-pinned. The library's
  supported range is unchanged (3.12 to 3.14).

### Fixed

- **A broken `config.toml` is one error line, not a traceback.** The
  update check runs before every human verb, so a file that was not TOML
  crashed bare `neosian`, `chat`, `configure` and `playground` alike.
  The shell now names the file and the way out (`neosian configure
  --delete`) at exit 1 (one JSON object under `--json`); `neosian status`
  reports it as a finding at exit 0, with keys read from the environment
  and the knob off.

## [1.0.0rc7] - 2026-09-12

The loop gains the SOTA knobs the review named: a budget stop, a
fallback ladder, per-call tools with a `tool_choice`, structured output
beside tools, streamed tool-call arguments, an hour-long cache, and a
cap on a tool result.


### Added

- **An hour-long prompt cache.** `AgentConfig(cache_ttl="1h")` writes
  every Anthropic breakpoint the agent makes (system prompt, tool block,
  last message) at the hour lifetime instead of the five-minute default.
  The trade is price: a five-minute write costs 1.25x the base input
  rate, an hour costs 2x, and reads cost the same either way, so the hour
  pays when the same prefix is re-sent beyond five minutes.
  `Usage.cost_micro_usd(model, cache_ttl=...)` and the run's ledger price
  the writes at whichever rate was asked for, so the budget ceilings and
  every reported cost already reflect it — `ModelPricing` gains the
  derived `effective_cache_write_1h_per_mtok`, and no rate card data
  moves. `ttl` is a GA parameter, so no beta is opened. Other providers
  ignore the setting, as they ignore `cache_conversation` (DESIGN §3,
  ledger #227).
- **A cap on the model's copy of a tool result.** `AgentConfig` gains
  `max_tool_result_chars`, **default 32,000** (`None` disables it): a
  tool result under it is sent exactly as before, over it the payload is
  cut and the envelope says how much went
  (`… [truncated 51204 chars]`). The envelope is never broken to make the
  number fit — it still parses, `success` still leads it so a wire can
  read a failure off the prefix, and `code`/`system_reminder` still reach
  the model. What your tool returned is untouched: `ToolResultEvent` and
  the `on_tool` hook carry the whole result. The budget is measured on
  the serialized envelope, so heavily escaped text is cut where it
  actually costs (DESIGN §3, ledger #228).

- **Tool-call arguments as they arrive.** The streaming vocabulary gains
  an eleventh frame, `tool_call_delta`, carrying `{tool_call_id, name,
  fragment}`: each piece of a tool call's arguments as the model writes
  it, before the finished `tool_call` frame (which is unchanged and
  still carries the parsed arguments). A fragment is a slice of JSON
  text and is never valid JSON alone. It is opt-in —
  `AgentConfig(stream_tool_arguments=True)` — because it is the only
  frame a turn can emit many of per call; with it off the stream is
  byte-identical to before. `StreamChunk` gains
  `tool_call_fragments: tuple[ToolCallFragment, ...]`, populated by both
  wires whether or not the frame is on, so a caller driving a client
  directly reads them too. Both wires already built arguments from
  fragments and concatenated them into a local buffer; now they forward
  as well as buffer (ECOSYSTEM §5, DESIGN §6, ledger #226).

- **Per-call tools and a `tool_choice`.** `Agent.run` and
  `AgentSession.run` take `tools=` (the registered tools this run may
  call, by name or by decorated function; `None` is all of them, `[]` is
  none) and `tool_choice=` (the new `ToolChoice` value type:
  `auto()`, `required()`, `none()`, `tool("search")`, with
  `parallel=False` where a wire has the knob). Both are resolved once at
  the dispatch funnel and ride the run context, so they cover both
  drivers and every fallback rung. A name the agent does not register, a
  forced tool outside the run's scope, and a forced call with no tools
  are each a `ConfigurationError` raised before any call is made. The
  last call after `max_tool_iterations` rounds carries no tools, so a
  forced choice is dropped with them rather than deadlocking it (DESIGN
  §3, ledger #224).
- **Structured output with tools.** A schema and a tool-enabled agent no
  longer exclude each other. With tools in play the schema rides a
  synthetic `final_response` tool whose arguments are the answer's
  fields: the model calls the real tools as it needs them and calls that
  one to finish, which ends the run the way text does. The call is the
  answer, not work, so it never dispatches and never appears in
  `tool_results`. With no tools in play (including under
  `ToolChoice.none()`) the schema still goes on the wire and the text is
  parsed, unchanged. `StructuredOutputToolsError` narrows to the one
  shape that cannot be honored, a schema under a `tool_choice` forcing
  some other tool, and now carries that tool's name; `stream=True` with
  a schema is still refused (DESIGN §3, §9.1, ledger #225).

- **A budget stop.** `AgentConfig` gains `max_cost_micro_usd` and
  `max_total_tokens`; a run that crosses either raises the new
  `BudgetExceededError` (`agent_budget_exceeded`, never retryable)
  carrying `kind`, `limit` and `spent` plus the billed usage. Both
  default to `None`. The ceiling lives on the run's usage ledger, the
  one place every billed call is folded, so it covers both paths, every
  fallback rung and the guardrail classifier's call with no parity to
  keep. Nothing is billed past the cap: the run stops on the call that
  crossed it, and a crossed budget never buys a fallback attempt, since
  the ceiling is the run's and no other model can fix it. A model
  registered without pricing cannot count against the cost ceiling and
  says so once per run at `WARNING`; `max_total_tokens` is the rail that
  fires on every model (DESIGN §3, ledger #222).
- **A fallback ladder.** `FallbackConfig` takes `models=[...]` beside
  the single `model=`, never both; a run walks the rungs in order until
  one answers. After construction `models` is the ordered tuple and
  `model` its first rung, so a one-rung ladder is the single fallback
  unchanged. Sticky state follows the rung that answered
  (`FallbackState.fallback_index`), and a sticky rung that fails keeps
  walking down before the main model's last try. A rung that cannot
  carry the conversation's media leaves the ladder rather than being
  attempted; a context overflow still raises rather than walking down
  into smaller windows. `FallbackExhaustedError` gains `attempts` —
  every `(model, error)` in trial order — while `main_*`/`fallback_*`
  keep naming the main model and a fallback rung, and the two-rung
  message is unchanged (DESIGN §3, ledger #223).

### Changed

- `BaseLLMClient.complete` and `.stream` take `cache_ttl`; a host's own
  client implementing the seam gains the parameter with a `"5m"` default,
  and `CacheTtl` is exported beside the seam's other parameter types.
- The OpenAI wire's streamed chunk reader moved to
  `llm/openai_stream.py` (an internal split for size-gate headroom, the
  way `anthropic_stream.py` was split out of `anthropic.py`).
- `BaseLLMClient.complete` and `.stream` take `tool_choice`; a host's
  own client implementing the seam gains the parameter with a `None`
  default. Anthropic's tool, tool-choice and output-schema converters
  moved to `llm/anthropic_tools.py` (an internal split for size-gate
  headroom, the way `anthropic_convert.py` itself was split).

## [1.0.0rc6] - 2026-09-12

The shipped pages read without an em dash.

### Changed

- The ten shipped docs pages title themselves with a colon, not an em
  dash (`Memory: the file school`); the values are quoted YAML, so a
  title carrying a `: ` survives the frontmatter round trip.
- Their bodies drop the em dash too: roughly 450 of them become a
  colon, a comma or a pair of parentheses, sentence by sentence. The
  48 empty-table-cell markers stay. `baselines.md`'s Fingerprints rows
  read `` `path`: sha256 ``, and the gate that reads them follows.
- `llms.txt` and its twin read the same way: no em dash in the front
  door either.

## [1.0.0rc5] - 2026-09-11

Cerebras rides the OpenAI wire; one implementation of that wire ships.

### Changed

- The two Cerebras rows (`gpt-oss-120b`, `qwen-3.8-27b`) are served
  through a shipped `OpenAICompatible` door on the generic client, like
  xAI and Gemini (DESIGN §19.3, ledger #218). `Provider.CEREBRAS` stays
  their provider row; `ProviderRouter.create_client_for` serves them and
  the provider-keyed `create_client(Provider.CEREBRAS)` refuses, naming
  it. The door gains two knobs the move earned: `reasoning_format` (sent
  in `extra_body` beside a reasoning effort) and `retry_temperature`
  (the value resent on a tool-call 400 when a temperature was in play).
- The OpenAI-compatible client reads both tool-error body shapes (the
  nested `error.code` and Cerebras's flat `tool_use_failed`), raises
  `ProviderError` on an in-band error frame mid-stream, and reads a
  null token count as zero.
- The installer's closing lines name the human path: `neosian setup
  --write`, `neosian status`, bare `neosian`; the two per-client install
  verbs stay for agents behind `setup`.

### Removed

- `cerebras-cloud-sdk` leaves the dependency list; the Cerebras adapter
  and its converter are gone (536 lines).

## [1.0.0rc4] - 2026-09-11

The shell for humans and agents, and the catalog current at the promise.

### Added

- The shell for humans and agents (NY, DESIGN §30): `neosian status`
  (is this machine set up — the home, the keys by source, this
  directory's scopes, per client MCP / hooks / a resolving interpreter,
  the last recorded session, the install shape; exit 0, findings are
  data), `neosian setup [--write]` (both installers for every client
  found), `neosian chat [PROMPT] [--model M] [--agent FILE] [--resume ID]
  [--json]` (the resident agent that knows neosian — a `docs` tool over
  the shipped pages — on the home's project layout; one turn from a
  PROMPT or piped stdin, `--model fake` keyless) and bare `neosian`
  opening it on a terminal, `neosian update [--check|--write] [--mode
  off|notify|auto]` with the `[update] mode` knob (a PyPI check on the
  human verbs only), `NEOSIAN_SCOPE` as `--scope`'s environment twin,
  `eval --json`, the help grouped by audience.

- `Model.GROK_4_6` and `Model.GEMINI_3_7_FLASH`: every shipped row is a
  `Model` member, a door row carrying its `OpenAICompatible` door on
  `ModelSpec.door` / `Model.door` (NW1, DESIGN §31); `neosian.catalog`
  keeps the old names as aliases of the members.
- `lookup_model` is a root export, and `AgentConfig`, `FallbackConfig`,
  `GuardrailsConfig`, `CompactionConfig` and `ReflectionConfig` accept a
  wire id string for `model` — `AgentConfig(model="gpt-oss-120b")` builds
  the same agent as the member; an unknown id raises `InvalidModelError`.
- Rows, with their sealed cards (the providers' pages as read
  2026-09-10): `Model.GPT_5_6_SOL`, `GPT_5_6_TERRA`, `GPT_5_6_LUNA`
  (`reasoning_effort=MAX` passes through on them), `CLAUDE_FABLE_5_1`,
  `GEMINI_3_8_FLASH`, `CEREBRAS_QWEN_3_8_27B`.
- The catalog clock: `ModelSpec.retires` and `ModelSpec.card_until` on
  every shipped row, and a keyless test that fails inside 30 days of
  either (Haiku 4.5's floor is 2026-10-15; Gemini's introductory card
  holds through 2026-12-31).
- `OpenAICompatible.json_mode` (`"json_schema"` | `"json_object"`) and
  `OpenAICompatible.echo_reasoning`: a `json_object` door sends the plain
  JSON mode with the schema prepended to the system prompt, an echoing
  door sends `Message.reasoning` back under its `reasoning_field` on
  assistant turns (NW1, DESIGN §31.4). The `deepseek` and `qwen` lanes
  are back in the external tier as candidates; a door lane's board runs
  under an in-loop ceiling that records a cut cell as `timeout`.

### Changed

- With no `--scope`/`--mount`, every shell verb (`memory`, `audit`,
  `mcp`, `record`, `serve`'s `/mcp`) resolves the working directory's
  project layout — the pair the installers render — instead of refusing;
  a directory with no derived name still exits 2. `configure` is
  non-interactive and catalog-driven (`--list`, `--provider NAME --key -`
  from stdin, `--delete`, `--json`; prompts only bare on a terminal) and
  `config.toml` lives under the home (`NEOSIAN_HOME`). With `--json` in
  argv a grammar error (exit 2) also prints one `{"error": "usage",
  "hint"}` object on stdout. On a terminal `docs <topic>`, `audit`,
  `memory view /` and `status` render (markdown, a table, a tree); under
  a pipe, `NO_COLOR` or `--json` the bytes are unchanged.

### Removed

- `simple-term-menu`: the playground's pickers and the arena's save
  prompt ride `rich.prompt`; nothing in the shell is platform-bound.
- `Model.GPT_5_MINI`, `Model.GPT_5_NANO`, `Model.GPT_5_PRO` (OpenAI shuts
  the snapshots down 2026-12-11), `Model.CEREBRAS_GEMMA_4_31B` (off
  Cerebras's public endpoints since 2026-09-03) and
  `Model.CLAUDE_OPUS_4_6` (legacy, superseded by Opus 5). A retired id
  leaves in the next release after its provider's date (README,
  Stability).

### Changed

- `Model.CLAUDE_SONNET_5`'s card is $2/$10 (cache read $0.20, write
  $2.50): the announced 2026-09-01 rise did not occur. `PRICES_AS_OF` is
  2026-09-10; `DEFAULT_MODELS[Provider.OPENAI]` is `GPT_5_6_SOL`. The
  measured set of the external tier is Sonnet 5, Sol, gpt-oss-120b,
  qwen-3.8-27b, gemini-3.8-flash and grok-4.6; gpt-5.1 and Gemini 3.7 ride
  the catalog probe.
- The shipped door rows no longer register at import: `registered_models()`
  starts empty, and registering an id the enum ships is refused naming the
  member. `RegisteredModel` is `(value, spec)`; its `door` is the spec's.
- The memory baseline pack's two wordform pins (`long-horizon-recall`'s
  deploy branch, `write-discipline`'s Postgres version) widened to the
  fact, and a store-truth failure line now carries each live document's
  opening bytes; `baselines.md` gains a Known limits section (NZ).
- `project.urls` Documentation points at https://docs.neosian.com — the
  wheel's docs pages and `llms.txt`, rendered per release; the README
  carries the docs badge and `llms.txt` names the online copy.

## [1.0.0rc3] - 2026-09-09

`uv add neosian` is the whole product, short of a database server.

### Changed
- The core dependency list carries every door but one: the `neosian`
  shell, the MCP server and client, the state process and the
  OpenTelemetry exporter install with the bare package (about 70 MB);
  the imports stay lazy, so `import neosian` loads none of them. The
  Postgres driver stays the one extra, `neosian[postgres]`, with `[all]`
  as its alias (ledger #206).
- The install says what it brings: `scripts/install.sh` lists what lands
  and its size before installing, `neosian version` names the doors and
  whether the driver is present, and README, the quickstart page and
  `llms.txt` carry one paragraph on it. README's install block is one line.
- The playground's `--menu` and `--arena` pickers state their Unix-terminal
  requirement in their own help text.

### Deprecated
- The `cli`, `mcp`, `otel` and `server` extras are empty aliases for this
  release so pinned `neosian[extra]==…` lines still resolve; they are
  removed in the next release.

## [1.0.0rc2] - 2026-09-08

The first rc's own findings, fixed at a tag the README can point at.

### Fixed
- README's lockup follows GitHub's theme: a `<picture>` with a dark source
  (`branding/logo-dark.svg`) beside the ink one; the OS-scheme file had
  vanished on a dark GitHub page over a light OS.
- CI's installer job accepted only final versions in the banner check.
- `scripts/install.sh` pins the release it shipped with by default (`--version`
  still overrides): uv refuses an unpinned pre-release while any final
  release exists on the index, yanked or not, so the one-liner landed
  nothing during the rc period.

## [1.0.0rc1] - 2026-09-06

The first published release: the repository public under `mausa-ai`,
`neosian` on PyPI by trusted publishing, the container on GHCR. A
pre-release — pin it explicitly; the API stability promise rides v1.0.0.

### Added
- Published: `uv add "neosian==1.0.0rc1"` from PyPI and
  `ghcr.io/mausa-ai/neosian:1.0.0rc1` from GHCR; `curl -fsS
  https://neosian.com/install | bash` once the site serves the installer.
- README: two terminal recordings after the one screen — a Claude Code
  session recorded through the hooks, and the next session opening on
  where we left off; the VHS tapes sit beside them under `branding/readme/`.
- The sdist declares its contents: the planning documents, `.claude/`,
  `.github/`, `branding/` and the import-linter cache never ship.
- `CHANGELOG.md` — this file; `make release` refuses a version without its
  section.
- The container image is published to `ghcr.io/mausa-ai/neosian:<X.Y.Z>` on
  release tags (amd64 + arm64); PyPI by trusted publishing (NX).
- `scripts/install.sh` — the curl installer: it finds `uv` or installs it
  from a pinned release, runs `uv tool install "neosian[cli]"` and checks
  the PATH; `--find-links` and `--version` are accepted.
- `SECURITY.md` — where to report, and the supported line. The public
  floor is LICENSE, README and this file; the DCO sign-off lives in
  README's Development section.

### Changed
- The install form is the PyPI pin (`neosian[extra]==X.Y.Z`); the git-URL
  form and the "private repository" wording leave README, `llms.txt` and
  the quickstart page; README links and the lockup are absolute at the
  release tag (PyPI renders the README). The topology page's appliance
  quickstart runs the published image.
- `SERVICES.md` moves to the repository root and the memory baselines
  become a shipped docs page (`neosian docs baselines`, run ids as text);
  the fingerprint gate reads the page.
- The repository's one uv pin — the Dockerfile, the installer and both
  workflows — moves from 0.9.11 to 0.12.10.
- The README is rewritten for two readers — 566 lines down to 233, badges
  and the agent door on one screen, the keyless quickstart first. The
  `memory_write`, `revert_memory` and approval-gate passages moved onto the
  `memory` and `agent` docs pages.

### Removed
- `CODE_OF_CONDUCT.md`, `CONTRIBUTING.md` and the issue and PR templates:
  the DCO sign-off and the conduct line live in README.

## [0.90.0] - 2026-09-05

### Added
- The provider client seam is public: `BaseLLMClient`, `CompletionResponse`,
  `StreamChunk`, `ToolDefinition` and `ClientFactory` are exported, and
  `ClientFactory` is keyed by `AnyModel` so registered and built-in models
  come through one door.
- `AgentConfig` gains `max_tool_iterations`, `timeout_seconds` (threaded to
  every provider SDK constructor) and a typed `memory` field;
  `GuardrailsConfig` gains `timeout_seconds` and `block_on_output`;
  `ContextPolicy` gains an `estimator` hook for a real tokenizer.
- `iterations_exhausted` on `AgentResponse`, on `DoneEvent` and in its wire
  payload — running out of tool iterations is now observable (ECOSYSTEM §5).
- `AuthenticationError`, and `ToolResult.code` with
  `tool_invalid_arguments` / `tool_execution_failed` opening the reserved
  `tool_` code family; `details=` is back-filled on every
  argument-taking exception.
- `Message.extra` and `StreamChunk.extra` carry provider-specific fields
  through the codec and the Anthropic adapter, both paths (ledger #167).
- Two new docs pages, `agent` and `tools` (`uv run neosian docs agent`),
  covering every configuration knob and the per-provider constraint
  fidelity table.
- A `cli` extra: `typer`, `rich`, `simple-term-menu` and `tomli-w` install
  with `neosian[cli]`; the console script prints an install hint and exits
  1 when the extra is absent (ledger #182).

### Changed
- Breaking: tool schemas are generated by pydantic from the function
  signature — nested models, `datetime`, `UUID`, `$defs` and nullable
  optionals are described correctly, `Args:` docstrings become parameter
  descriptions, unannotated parameters are refused, and arguments are
  validated before the tool body runs (a failure returns a
  model-repairable `tool_invalid_arguments`). `strict: true` is emitted on
  the OpenAI and Cerebras wires (ledger #176–#181).
- Breaking: `Agent(max_tool_iterations=…)` moved onto
  `AgentConfig(max_tool_iterations=…)` with no compatibility shim.
- Breaking: the CLI dependencies left the core install — plain `pip install
  neosian` no longer brings `typer`/`rich`; the `python -m` doors stay core.
- Breaking: `python -m neosian.audit` is now `python -m neosian.ledger`;
  the module was renamed so `from neosian import audit` resolves to the
  exported function rather than a shadowing submodule.
- `AgentConfig.system_prompt` accepts a plain `str`; the `SystemPrompt`
  NewType is retired.
- `import neosian` loads no provider SDK — each client is imported inside
  its router branch (ledger #183).
- Provider SDK floors are capped at their next major, and the `psycopg`
  floor moves to 3.2.10 (the first release with a CPython 3.14 wheel).
- Anthropic tool results carry `is_error` when the tool failed.

## [0.89.0] - 2026-09-04

### Added
- `neosian export DIR` and `neosian import DIR` move a store's contents
  whole — memory scopes and conversations, with their version history —
  between any pair of shipped stores. The archive format is the `FileStore`
  layout itself, so one code path covers every pair (ledger #163–#166).
- `transfer(source, target)` as the library form, and a `Portable` protocol
  beside the ABCs (`scopes`, `conversations`, `restore_scope`,
  `restore_conversation`) implemented by `FileStore`, `PostgresStore` and
  `RemoteStore`; export itself runs privilege-free over the ABC reads.
- `ConversationArchive`, `ScopeArchive`, `TransferReport`, `UnitReport` and
  `ConversationConflictError` exported; `render_turn` and
  `render_projection` made public.
- Four `store/*` routes on the state process at `WIRE_VERSION` 3, so a move
  can cross the network.

### Changed
- The unit of a transfer is one scope or one conversation. A preflight
  refuses the whole run when a target unit is occupied (`target_occupied`,
  `agent_conversation_conflict`); each unit lands atomically, never merged
  and never overwritten.

### Fixed
- Postgres: `ORDER BY 1 COLLATE "C"` bound to the integer column in the
  portable listing — the union is now wrapped.

## [0.88.0] - 2026-09-04

### Added
- The agent consumes MCP servers as tools: `async with
  McpServer.stdio(...) as server` (also `.http(...)` and `.in_process(...)`)
  with `tools=[*server.tools]`. The caller owns the connection, the core
  stays stateless, and a bridged tool is an ordinary tool, so every
  existing seam applies (ledger #158–#161).
- Bare tool names by default with `prefix=` to disambiguate; a name
  collision is refused naming the server.
- `McpConnectionError` (`tool_mcp_connection_failed`) covers connecting
  alone. A server's `is_error` is relayed in band, text results are joined,
  `structured_content` arrives as data, and media results are marked.
- `ToolMetadata.origin` records which server a tool came from;
  `examples/mcp_client_example.py` shows the shape.
- `Transport.MCP` on the evaluation harness, driven by the official client.

## [0.87.0] - 2026-09-04

### Added
- Skills are documents: a skill is the document `skills/<name>` under any
  memory mount, so versions, receipts, revert, redaction and the audit
  trail are the store's, and `memory create` is the write path (ledger
  #154–#157).
- Skills are served over MCP both as read-only tools and as prompts (a
  slash command in Claude Code), from one factory for stdio and `/mcp`.
- The skill tools register wherever the memory tool does and read the store
  live; a `skills` docs page joins the manifest.

### Changed
- Breaking: `description` is the one required frontmatter key. `name` is
  optional and must match the address when present; `version` and `owner`
  are never read from frontmatter — the address is the name.
- `skill_duplicate_name` is retired to an unreachable shell: one mount
  cannot hold two skills under one name.

## [0.86.0] - 2026-09-04

### Added
- Link handles: long URLs, paths and ids in compacted history are replaced
  by `[link N]`, numbered by first appearance over the append-only turn
  history. The numbering is a pure function of the history, so nothing is
  stored and handles survive compaction (ledger #150–#153).
- Handles expand back to their full value inside tool-call arguments only;
  the model's own text is never rewritten. A handle into another
  conversation reads `[link <id>:N]`, numbered independently, and never
  expires.
- `LinkRegistry` on the `neosian.conversation` facade; `LINK_CHARS` is 48.

### Changed
- Clipping is atom-safe everywhere in the projection: a URL, path, id or
  handle is kept whole or dropped, never split mid-token. Measured
  keylessly at 483 → 223 estimated tokens on an eight-turn link-heavy view.

## [0.85.0] - 2026-09-04

### Added
- One home for every project and agent: `~/.neosian` (or `NEOSIAN_HOME`) is
  the store on every argv entry point when no flag names one (ledger
  #146–#149).
- `home()`, `project_scope()` and `project_mounts()` exported; both
  installers render a two-mount layout — `user:<login>` and
  `user:<login>/proj:<slug>`, the slug taken from the working directory's
  basename — into the client config they write.
- `neosian serve` and the `neosian record` spool default to the home.

### Changed
- Recorded foreign-agent sessions are filed under `/project`.

## [0.84.0] - 2026-09-03

### Added
- A session-start read verb: `neosian record` answers Claude Code's and
  Codex's `SessionStart` with where the work left off — the session's own
  record after a compaction, otherwise the three most recent, under one
  budget (ledger #141–#145).
- `recall_turn` over MCP: `create_memory_server(conversations=…)` serves a
  cross-conversation recall tool, so a foreign agent can read another
  session's turns; both entry points pass their store.
- The shipped evaluation pack gains a `cross-client` scenario.

## [0.83.2] - 2026-09-03

### Added
- OpenCode joins the client table: `neosian record install --client
  opencode` writes a plugin whole to
  `.opencode/plugins/neosian-record.js` from a shipped template, and the
  memory installer merges OpenCode's own entry shape into `opencode.json`
  (ledger #140).
- A conversation- or task-scoped `board` mount and read-only, log-projected
  views of another conversation: `Conversation(board=…, context=…)`,
  `ConversationView`, and `recall_turn(conversation=…)` over the views'
  allowlist. Views are frozen per instance and refreshed at the compaction
  boundary; the host decides what is shareable (ledger #136–#139).

### Removed
- Breaking: the blackboard is gone — `BlackboardProvider`,
  `FileBlackboard`, `BlackboardEntry`, `BlackboardName`,
  `BlackboardError`, the package and its three tools. Edit-only mounts and
  the new `board` mount subsume it; its error codes are kept as retired.

## [0.83.1] - 2026-09-03

### Added
- Codex joins the client table: `neosian record install --client codex`
  writes the project's `.codex/hooks.json` with a trust hint, and the
  memory installer prints the registration for Codex's own CLI to write
  (ledger #135). A headless `codex exec` needs
  `--dangerously-bypass-hook-trust` before hooks fire.


## [0.83.0] - 2026-09-03

### Added
- `neosian record` reads one agent hook payload on stdin and lands a
  foreign agent's session in the store as an ordinary conversation turn,
  authored `<agent>:<session_id>`, plus a `sessions/<session>` document
  (ledger #134).
- `neosian record install --client claude-code [--write]` writes the hook
  registration into the project's `.claude/settings.json`,
  key-preserving and idempotent.
- `neosian audit --scope S` — one ledger view over every substrate (files,
  Postgres, and the state process via `--url`): what was done, by whom and
  when, plus the redaction trail.
- An actor grammar every neosian writer speaks: `Actor`, `parse_actor`,
  `actor_matches`, `ACTOR_PATTERN`, `ACTOR_MAX_LENGTH`, plus `AuditEntry`,
  `MemoryRedaction` and `audit()`.
- Conversation turns record who appended them (an additive author field).
- The state process asserts who writes: `NEOSIAN_SERVE_TOKEN` accepts a
  per-client token table and the server prefixes the actor it records.
- An `agents` docs page carrying the per-agent client table.

## [0.82.1] - 2026-09-02

### Added
- `ReflectionResult.degraded` and `MaintenanceResult.degraded` name the
  failure when a model call degrades, leaving the affected turns pending
  for a later retry (ledger #128).

### Changed
- One request-body ceiling applies to every surface of the state process,
  `/mcp` included, replacing the per-route reader.
- A compacted transcript shares the payload budget with the rest of the
  request, and the fold latches once applied.
- DESIGN §7's promised prompt-registry override is dropped: prompts stay a
  pure read over a dict frozen at import, and the consumer seams are a
  custom `PolicyCategory` list, a user `@Tool` description, and the
  fingerprint-gated memory packs (ledger #129).

### Fixed
- Context-window overflow is classified before the tool retry on every
  client, at HTTP 400 and 413; a 429 "request too large" is non-retryable
  and is not an overflow.
- OpenAI-shaped wires: any terminal finish reason flushes accumulated tool
  calls, usage is read off whichever chunk carries it, a refusal becomes
  content with a `refusal` stop reason, and temperature is sent only when
  explicitly passed (`LLMDefaults.TEMPERATURE` is gone).
- Anthropic: tool results coalesce into one message and multiple system
  blocks join; truncated tool-call JSON names the stop reason and reports
  one `tool_arguments` error.
- Guardrail spend reaches the run's usage ledger; every nested stream
  closes with its consumer, and a shielded tool task no longer outlives
  cancellation.
- The store wire refuses a JSON number where document content belongs.
- Every timestamp neosian writes is tz-aware UTC; the console script boots
  without a TTY, and credential files are written `0600`.


## [0.82.0] - 2026-09-02

### Added
- xAI and Gemini ship as registry providers, promoted on two green
  dispatched baseline runs each: `neosian.catalog` exports `GROK_4_6` and
  `GEMINI_3_7_FLASH` (ledger #124).
- `CATALOG_SPECS` and the `neosian.catalog` facade give the shipped model
  rows one home.
- The CLI playground streams its replies.
- A demo tour: five new examples under `examples/` with the verbatim
  transcripts in `docs/tour/`.

### Changed
- Kimi remains a candidate; DeepSeek and Qwen leave the slate — their
  structured-output and tool-call behaviour did not pass the gate.

### Fixed
- A streamed tool turn that finishes with `stop` still delivers its
  accumulated tool calls on the OpenAI-compatible wire.
- Provider extras on tool calls round-trip through `ToolCall.extra`, so
  Gemini's thought signature survives every loop.

## [0.81.0] - 2026-09-01

### Added
- Models register through the OpenAI-compatible door: `register_model`,
  `OpenAICompatible`, `RegisteredModel` and `AnyModel` let a host add a
  model and its pricing without a new client, sharing one unchanged
  `ClientFactory` (ledger #118–#122).
- A global, write-once model registry; user-supplied prices sit outside the
  `PRICES_FINGERPRINT` gate, while shipped rows register at import.


## [0.80.0] - 2026-08-31

### Added
- The state process: `neosian serve` (and `python -m neosian.server`)
  serves memory and conversations over HTTP with MCP mounted at `/mcp`.
  New `server` extra (Starlette + uvicorn).
- `RemoteStore` implements both storage ABCs over the wire and passes both
  conformance kits against both backends. Capability is transmitted by an
  async `connect()` factory returning a per-capability class, so
  `type(store)` still answers (ledger #109).
- `build_app` on the `neosian.server` facade; twelve routes behind a
  `WIRE_VERSION` handshake whose `connect` refuses a skewed client.
- Bearer-token auth from `NEOSIAN_SERVE_TOKEN`, environment only; the
  process refuses to start when it is unset (ledger #110).
- A multi-stage, uv-locked `Dockerfile` with `/data` as the default root —
  built and smoked, deliberately not published (ledger #114); plus
  `make test-container`.
- `Transport.HTTP` on the evaluation harness — the fifth transport, so the
  shipped pack also runs over the wire (ledger #113).
- A `topology` docs page: when to embed the library and when to run the
  daemon, with the one-writer rule.

### Changed
- Breaking: playbooks are skills. `Playbook`, `PlaybookName`,
  `PlaybookLoadError`, `load_playbook`, `load_playbooks`,
  `AgentConfig.playbook_dir`, the `list_playbooks` / `load_playbook` tool
  names and all six `playbook_*` error codes are renamed to their `skill`
  spellings — total erasure, no alias and no deprecation window (ledger
  #112). The on-disk format is unchanged, so no user file moves.
- `RemoteStore` re-raises what `FileStore` raises: the envelope
  round-trips `code` and `details`, with `value_error` as the
  non-registry sentinel and no new error codes (ledger #111).
- The HTTP wire is deliberately not an ECOSYSTEM seam — skew is a version
  question, answered by `WIRE_VERSION` (ledger #108).

## [0.79.0] - 2026-08-23

### Added
- A tool-approval gate: `AgentConfig.tool_gate` takes one sync-or-async
  approver with complete authority over every tool call, checked inside
  `execute_tool` — the leaf both entry points share, so blocking and
  streaming behave identically. On the streaming path the pause is visible
  as `tool_progress` frames (ledger #105).
- `ToolApprovalRequest`, `ToolDecision` and `ToolGateConfig` exported.

### Changed
- A denial is in band: the run continues with a failed `ToolResult` the
  model can adapt to, `on_tool` fires with it, and no memory-write receipt
  (and so no `memory_write` event) is produced.
- Default-deny is fixed in code — a timeout (60 s by default, `None`
  waits), an approver exception and a malformed return all deny and name
  the cause. There is no fail-open switch (ledger #107).
- The event vocabulary stays at ten: no approval frame on the wire
  (ledger #106).

## [0.78.0] - 2026-08-22

### Added
- Edit-only mounts: `Mount(edit_only=True)` fixes the document set — the
  documents may be edited but not created, deleted or renamed (argv token
  `eo`, exclusive with `ro`), raising `MemoryEditOnlyMountError`
  (ledger #103).
- Three operator verbs on the memory CLI, all keyless: `versions PATH
  [--limit]` (the audit trail as text, full rows including content under
  `--json`), `redact PATH [--all]` (erasure; scope-wide only with the
  explicit flag) and `revert PATH --version N` (ledger #104). None is a
  model-reachable tool command.

### Changed
- The memory index marks edit-only mounts. Maintenance skips them whole and
  names its model-stage refusals; reflection sees them annotated and
  degrades a proposed create at the dispatcher.

## [0.77.0] - 2026-08-22

### Added
- A content-free `memory_write` event is emitted after the `tool_result`
  of every successful mutating memory command — ECOSYSTEM §5's event
  vocabulary grows from nine to ten. `MemoryWriteEvent` exported
  (ledger #99).
- `MemoryWriteReceipt` rides a `ToolResult` field that `to_json()`
  ignores, so all four transports' wire envelopes stay byte-identical
  (ledger #98).
- `revert_memory(config, path, version=, actor=)` — undo as an append, on
  the newest row only (`memory_conflict` / `revert_stale` otherwise),
  refusing redacted history (ledger #101).

### Changed
- Memory writes made inside a conversation are actored
  `<conversation_id>#<turn>`, resolved per command under the send lock
  (ledger #100).

## [0.76.0] - 2026-08-22

### Added
- The memory index pages at scale: hot document lines newest-updated
  first, per-directory fold lines and a mount-total floor, under a
  `budget_chars` keyword (8192 by default). The render is byte-identical
  under budget, deterministic across store instances, and every document
  stays named or covered — a 500-document root folds inside the budget
  (ledger #94).
- The evaluation harness gains seeded documents (`SeedDocument`, with an
  `age_days` backdate) and a `maintain:` session step (ledger #95–#96).

## [0.75.0] - 2026-08-22

### Added
- `run_maintenance` and `neosian memory maintain` — the gardener, explicit
  only, with no conversation rider. A deterministic stage merges
  byte-identical duplicates and prunes empty documents keylessly; `--model`
  adds a semantic pass that may also promote a document across mounts
  (ledger #90–#91).
- `MaintenanceResult` and `MaintenanceWrite` exported; spend rides the
  result.

### Changed
- Deletion is gated on `min_age` (7 days by default), redacted documents
  take no operation, and read-only mounts are structural (ledger #92).

## [0.74.0] - 2026-08-21

### Added
- `Conversation.reflect()` writes memory from a session's transcript in one
  structured call over every writable mount's live bodies, restricted to
  create/str_replace/delete and actored by the conversation id.
  `ReflectionConfig(enabled=True, model=None)` runs it as a default-on
  rider on `aclose()`, which now returns `ReflectionResult | None`
  (ledger #85–#88).
- `ReflectionConfig`, `ReflectionResult` and `ReflectionWrite` exported.

### Changed
- Reflection degrades rather than raises: a failed call leaves the pending
  turns for a later attempt, and a held send lock skips with a warning —
  the connection pool always closes. The frozen memory index is not
  refreshed, so the writes surface in the next conversation.

### Fixed
- The reflection schema is strict-mode compatible — per-command,
  all-required variants in a plain `anyOf` union, so OpenAI's strict
  structured output stops rejecting the call.

## [0.73.0] - 2026-08-21

### Removed
- Breaking: Groq exits the registry — the client module, the provider enum
  row, four model rows with their specs and pricing, the SDK dependency,
  the router branch and the CLI rows. Provider membership is now gated on
  two consecutive green dispatched baseline runs (ledger #84).

### Changed
- Breaking: `AgentConfig.model` defaults to `CEREBRAS_GPT_OSS_120B`.
- Breaking: the guardrail classifier no longer runs on a hard-wired
  safeguard model. `GuardrailsConfig.model` defaults to the agent's own
  model, the classifier runs through the ordinary client seam (so
  `client_factory` is honoured and guardrails are keylessly testable), no
  explicit temperature is sent, and a missing guardrail-provider key raises
  at construction rather than failing open.

## [0.72.0] - 2026-08-21

### Added
- OpenTelemetry: `neosian.otel.otel_hooks()` returns plain `AgentHooks`
  that emit flat post-hoc spans under the gen_ai semantic conventions —
  never message content, arguments or results. New `otel` extra, API only
  (ledger #83).
- `docs/BASELINES.md`: the first published per-provider memory baselines,
  methodology before numbers, with sha256 fingerprints of `memory.yaml`
  and the shipped pack gated by the unit suite.
- The shipped evaluation pack grows to six scenarios (contradiction,
  long-horizon recall, correct-wrong-memory) plus three negatives.

### Changed
- Document expectations accept a `path_prefix` region: exactly one live
  document under it satisfies `content`, two is a duplicate, and
  `versions`/`actions` apply to the match. Exact `path:` keeps its
  strictness (ledger #82).

## [0.71.0] - 2026-08-21

### Added
- `neosian memory <cmd> --scope SCOPE` puts the six memory commands on the
  shell — the fourth transport for one shared tool definition — with
  `--json` returning the envelope verbatim; `python -m neosian.memory` is
  the PATH-free twin (ledger #77).
- `neosian docs [topic]` prints the shipped documentation pages straight
  from the wheel: quickstart, memory, cli, mcp, topology.
- `neosian mcp install --client <c> [--write]` prints or applies an MCP
  client registration: a key-preserving merge that refuses an unparseable
  config, writes an absolute root, never writes the DSN, and refuses a
  missing client directory rather than creating it (ledger #80–#81).
- `llms.txt` at the repository root with a byte-identical twin shipped in
  the wheel; its install pin is tied to `__version__` (ledger #79).

### Changed
- Breaking: the Postgres DSN environment key for every argv entry point is
  `NEOSIAN_POSTGRES_DSN`, replacing `NEOSIAN_MCP_POSTGRES_DSN` with no
  alias (ledger #76).
- `FileStore` is documented as one writer per root (ledger #74).

## [0.70.0] - 2026-08-21

### Added
- The README rewritten to match the tree (16 sections): the opt-in stack,
  a `Conversation` quickstart, memory/storage/MCP snippets, the keyless
  `FakeProvider` section with `client_factory` injection, hooks,
  evaluation including `kind: memory`, and a Stability section naming the
  four public surfaces.
- Distribution metadata: description, keywords, classifiers and project
  URLs.

### Changed
- ECOSYSTEM §10 lists `ConversationStore` and `ConversationStoreContract`;
  §6 blesses the shipped `agent_conversation_*` codes and declines a
  `conversation_` prefix; §11 states that SemVer is guaranteed from
  v1.0.0 (ledger #71).
- The release first cut as `v1.0.0` was withdrawn and re-cut as `v0.70.0`
  before any consumer vendored it — a version number is a promise, and 1.0
  waits for a stronger surface (ledger #73).

## [0.69.0] - 2026-08-21

### Added
- `kind: memory` evaluation configs score a scenario against store truth,
  not against the response: `MemoryEvalConfig`, `MemoryScenario`,
  `MemorySession`, `DocumentExpectation`, `StoreExpectation` and
  `Transport` join the `neosian.evaluation` facade.
- The shipped pack `examples/eval_memory_baseline.yaml`, green with zero
  API keys.

### Changed
- Transports are the variants axis of a memory evaluation, and every red
  names the store root it ran against, so a failure is inspectable
  (ledger #64, #69).

## [0.68.0] - 2026-08-21

### Changed
- Breaking: the evaluation surface is facade-only. `EvalCase`,
  `EvalConfig`, `EvalResult`, `EvalTurn`, `Expectation`,
  `ToolCallCapture` and `TurnResult` leave the root `__all__` for
  `neosian.evaluation`, which exports 33 names.
- Breaking: evaluation configs are schema v2 — `kind:` from day one,
  strictly checked keys and models validated at load, with migration hints
  for the v1 spellings (`prompts:`, `mock_response:`, `on_success:`).
- Breaking: matchers are typed and strict — `bool` is not `1`, there is no
  `str()` coercion, `int`↔`float` is kept, and the first-call tool rule is
  enforced. Tools are stubbed by default, with `execute_tools` to opt in.
- `neosian eval` exits 1 on any failure and writes a schema-2 artifact;
  two new codes (`eval_config_unknown_key`, `eval_model_unknown`).

## [0.67.0] - 2026-08-20

### Added
- Memory over MCP: `python -m neosian.mcp --root DIR --scope user:me`
  serves the same `memory` tool over stdio from the same store, with the
  memory prompt pack as the server's instructions;
  `create_memory_server` on the new `neosian.mcp` facade and a `neosian
  mcp` CLI pass-through. New `mcp` extra (ledger #50–#52).
- Mounts on the command line as `--mount scope=…,path=…[,ro]`, with
  `--scope` as sugar for one read-write mount at `memories`; the Postgres
  DSN arrives by environment variable only, never on argv (ledger #53).

## [0.66.0] - 2026-08-20

### Added
- Anthropic server-side context compaction behind
  `AgentConfig.server_compaction`: `CompactionBlock` joins the
  `ContentBlock` union and round-trips through the codec, the streamed
  deltas and the assembled message, with its tokens folded into `Usage`
  on both paths (ledger #45–#48).
- `ModelSpec.supports_compaction_blocks` gates pre-flight and fallback;
  the OpenAI-compatible converters reject the block.

### Changed
- Assistant messages may now carry a list of text plus compaction blocks;
  media content in an assistant message still raises. `Conversation` warns
  under the flag, since a projection would drop the blocks (ledger #49).

## [0.65.0] - 2026-08-20

### Added
- Native Anthropic memory: `AgentConfig.native_memory` sends the
  schema-less `{"type": "memory_20250818", "name": "memory"}` tool
  definition instead of the function schema — a pure transport swap over
  the same store, with `cache_control` still valid on the native entry
  (ledger #41).
- The reference argument vocabulary ships first-class: the `file_text`
  alias and `view_range` slicing with real line numbers.

### Changed
- The flag never raises. It is inert with one warning per condition on
  non-Anthropic models, the wire description drops but
  `memory_system_section` stays verbatim, and no `ModelSpec` field or
  fallback gate is involved (ledger #42–#44).

## [0.64.0] - 2026-08-20

### Added
- Pool tuning on `PostgresStore(dsn, *, min_size=4, max_size=None,
  pool_timeout=30.0)`; passing nothing keeps psycopg's own defaults, and
  each value is guarded with a plain `ConfigurationError`.
- `examples/fastapi_chatbot.py` — two web workers on one conversation, and
  the reference implementation of the event relay: keepalive comments on
  the host's timer with the pending `__anext__` held in a persistent task
  (a `wait_for` would cancel into the agent's generator), a code-only
  `ErrorEvent` for a `NeosianError`, and `finally: cancel()` as the
  disconnect path.

## [0.63.0] - 2026-08-20

### Added
- `PostgresStore` implements both storage ABCs on one autocommit pool:
  single-statement CTE mutations, a primary-key retry that makes
  `expected_version` race-safe, and
  `supports_optimistic_concurrency=True`. The store never owns a
  transaction (ledger #34–#39).
- Shipped DDL: `apply_schema()` and `python -m neosian.schemas postgres`
  render an idempotent, `{{schema}}`-parameterized script with
  RLS-friendly ownership keys on every row.
- The first optional extra, `postgres`; core imports stay driver-free.
- `NEOSIAN_TEST_POSTGRES_DSN` and `make test-postgres` for the Postgres
  suite.

## [0.62.0] - 2026-08-20

### Added
- `Conversation` owns one lazy `AgentSession`, rebound rather than rebuilt
  at a compaction boundary so the client cache stays valid; public
  `aclose()` (idempotent) plus `__aenter__`/`__aexit__`, which do no I/O
  on entry. Sticky fallback now spans sends (ledger #33).

### Changed
- Breaking: the CLI playground is rebuilt on `Conversation`. Conversations
  resume by id against a store at `<cwd>/.neosian`; `--resume` refuses a
  path-shaped argument, and the per-session `Session` JSON file with its
  save-at-exit is gone.
- `--menu` model selection no longer silently drops nine configuration
  fields.

## [0.61.0] - 2026-08-20

### Added
- Compaction v1: `CompactionConfig` (default on) and `CompactionResult`.
  At a boundary, pending turns become model-written digests which fold
  into fixed-aligned epoch summaries in one batched write; public
  `compact()` runs regardless of `enabled`.
- `recall_turn` re-hydrates a folded turn verbatim
  (`create_recall_turn_tool`), and a rendered view carries
  `[recall_turn(n)]` pointers where it clipped.

### Changed
- Every distillation failure warns and degrades rather than raising; a
  failed fold is retried at the next boundary. Compaction spend folds into
  the conversation's usage (ledger #29).

## [0.60.0] - 2026-08-19

### Added
- `Conversation` — the opt-in persistence layer around the stateless core:
  send blocking or streaming persisting identical turns, resume by id, the
  memory tool rebound with `actor=<conversation_id>`, and a frozen memory
  index injected once (DESIGN §9).
- A separate `ConversationStore` ABC with store-assigned gapless turn
  numbers and projections in the ABC from day one; `FileStore` implements
  both seams, and `ConversationStoreContract` ships in
  `neosian.conversation.testing` (ledger #21, #23).
- The message codec is public — `message_to_json` and `message_from_json`
  (ledger #22) — alongside `ConversationTurn`, `ConversationProjection`,
  `parse_conversation_id` and `CONVERSATION_FORMAT_VERSION`.
- Three `agent_conversation_*` error codes (ledger #24).

### Changed
- `Agent.config` and `Agent.max_tool_iterations` are read-only properties.

### Fixed
- On the streaming path `on_turn` now fires before the terminal event at
  all three sites, so a consumer that has seen `done` holds the persisted
  turn.

## [0.58.0] - 2026-08-19

### Added
- One `memory` tool with a `command` enum — view, create, str_replace,
  insert, delete, rename — auto-registered by `AgentConfig.memory`
  (ledger #19). Unknown commands and missing arguments fail correctively
  rather than raising.
- `MemoryConfig` and `Mount(scope, mount_path, read_only, description)`:
  at least one mount, unique mount paths, and the first path segment picks
  the mount. `create_memory_tool` and `memory_system_section` exported.
- The memory prompt pack ships as `assets/prompts/memory.yaml`; the tool
  description stays under the 1024-character OpenAI-compatible cap.
- `examples/memory_agent.py`, and a playground that injects the memory
  section and builds the agent inside one event loop.

### Changed
- Every `MemoryStoreError` reaches the model as a corrective
  `ToolResult.fail("[code] message")` with a per-code hint.
- `view /` renders the memory index verbatim; documents are line-numbered
  and a redacted document is labelled rather than looking empty.

## [0.57.0] - 2026-08-19

### Added
- The memory storage seam: the `MemoryStore` ABC (seven abstract async
  methods, no `__init__`, no connection, no DDL), the frozen
  `MemoryDocument` / `MemoryEntry` / `MemoryVersion` types, and
  `MEMORY_FORMAT_VERSION`.
- `FileStore`, the reference implementation: an exact envelope codec, a
  JSONL sidecar as the version-counter truth, atomic same-directory
  writes, symlink containment, best-effort `expected_version`, and a
  `redactions.jsonl` erasure trail.
- The scope grammar (`Scope`, `parse_scope`, `SCOPE_PATTERN`,
  `SCOPE_MAX_LENGTH`) and the document-path grammar; a 512-character scope
  survives `NAME_MAX` by percent-encoding one directory per segment.
- `MemoryStoreContract`, the public conformance kit, in
  `neosian.memory.testing` — `pytest` is never a runtime dependency.
- Seven `memory_*` error codes under a base `MemoryStoreError`, plus the
  `Clock` protocol and `SystemClock`.

## [0.56.0] - 2026-08-19

### Added
- `ContextPolicy` — a default-on, deliberately underestimating character
  heuristic checked once per attempt before the call. Fallback to a
  model with a smaller window is refused, and caller-input errors
  (overflow, unsupported content) re-raise unwrapped with usage attached
  (ledger #16–#17).
- `event_schemas()` and `python -m neosian.schemas events [--out DIR]`;
  `sse_stream()` and `ErrorEvent.from_exception` for hosts that relay.
- The evaluation runner accepts a per-case `script:`, making eval runs
  keyless end to end, and rebuilds conversational context from
  `turn_messages`.
- `llm/codec.py` gives sessions full-fidelity save and load; the CLI
  playground persists the user message and `turn_messages` verbatim, and
  `--resume PATH` replays them.

### Changed
- Breaking: `run(stream=True)` returns `AsyncIterator[AgentEvent]` — nine
  frozen dataclasses in `agent/events.py`, stamped by one sequencer with
  `ReadyEvent` first, sequence numbers from 1 and continuity across
  fallback. Terminals carry `usage_by_model` and `DoneEvent.model` is the
  API-reported model. Payloads carry an `event` discriminator key
  (ledger #15).
- Breaking: the `heartbeat` event is renamed `tool_progress` and carries
  `elapsed_ms: int`.

### Removed
- Breaking: the old SSE layer is deleted — `streaming.py` with
  `SSEEventType`, `error_event`, `heartbeat_event` and `reasoning_event`.
  The library still raises on failure and never emits an error frame
  itself; hosts relay one via `ErrorEvent.from_exception`.

## [0.55.0] - 2026-08-19

### Added
- `AgentHooks` — `on_turn`, `on_llm_call`, `on_tool` and `on_fallback`,
  taking frozen event objects, sync or async, swallowed unless strict and
  awaited inline for sequence determinism; plus `TurnEvent`,
  `LlmCallEvent`, `ToolEvent` and `FallbackEvent`.
- `AgentResponse.turn_messages` — a replayable per-attempt message
  snapshot whose last element is the response message.
- `LLMError.usage` and `LLMError.usage_by_model`: a failed run carries its
  billed usage on both the blocking and the streaming path, replacing an
  internal smuggle. A blocked response keeps its billed usage.

### Changed
- `AgentResponse` is frozen with slots and tuples and gains
  `usage_by_model`; `StreamChunk.model` is populated by every client.
- The agent's two entry points collapse into one `_dispatch` funnel over a
  frozen `RunContext`, whose `acquire` is the client seam. The private
  `*_with_session` twins are gone, so a test that patched them moves to
  the sibling modules.

### Fixed
- Under fallback, the second attempt no longer inherits the failed main
  attempt's mutated history; the per-attempt usage ledger is inherited
  instead.


## [0.54.0] - 2026-08-18

### Added
- `neosian.fake` — `FakeClient`, `FakeScript`, `FakeTurn`, `FakeCall`,
  `StreamShape` and `FakeScriptExhaustedError`, with three FakeProvider
  models in the real registry (a deliberate capability split) and failure
  injection through the provider wrap, so the library is exercisable with
  zero API keys. `AgentConfig.client_factory` is honoured at every
  client-creation site.
- Machine-readable error codes: every exception carries `code`,
  `retryable` and `details` (47 codes, append-only), exposed as
  `ERROR_CODES` and `python -m neosian.schemas errors`. New
  `ContextWindowExceededError` and
  `ProviderError(provider, message, *, status, retryable, request_id)`,
  with `cause_code` and `provider_status` on terminal errors.
- `cost_micro_usd`, `format_micro_usd`, `MICRO_PER_USD`,
  `PRICES_FINGERPRINT` and `ModelUsage`.

### Changed
- Breaking: money is integer micro-USD with ceiling division.
  `ModelPricing` fields are int µ$/MTok, and `Usage` and `ModelPricing`
  are frozen with slots.
- Breaking: token classes are renamed `cache_read_tokens` and
  `cache_write_tokens`; the streamed usage keys follow the same
  vocabulary.
- Every shipped prompt — the guardrail classifier, six policies and six
  tool descriptions — moved to `assets/prompts/*.yaml` with `{{var}}`
  interpolation, loaded fail-fast at import.
- Every provider `complete`/`stream` body is wrapped, so a provider error
  arrives as a typed neosian error with its cause attached.

### Removed
- Breaking: the float `cost()` accessor is gone; use `cost_micro_usd`.

### Fixed
- Input-guardrail results no longer drop `model=` from the response.
- Both entry points share one `_validate_run`, so neither can skip a
  guard.

[Unreleased]: https://github.com/mausa-ai/neosian/compare/v3.2.0...HEAD
[3.2.0]: https://github.com/mausa-ai/neosian/compare/v3.1.0...v3.2.0
[3.1.0]: https://github.com/mausa-ai/neosian/compare/v3.0.4...v3.1.0
[3.0.4]: https://github.com/mausa-ai/neosian/compare/v3.0.3...v3.0.4
[3.0.3]: https://github.com/mausa-ai/neosian/compare/v3.0.2...v3.0.3
[3.0.2]: https://github.com/mausa-ai/neosian/compare/v3.0.1...v3.0.2
[3.0.1]: https://github.com/mausa-ai/neosian/compare/v3.0.0...v3.0.1
[3.0.0]: https://github.com/mausa-ai/neosian/compare/v2.20.0...v3.0.0
[2.20.0]: https://github.com/mausa-ai/neosian/compare/v2.19.0...v2.20.0
[2.19.0]: https://github.com/mausa-ai/neosian/compare/v2.18.0...v2.19.0
[2.18.0]: https://github.com/mausa-ai/neosian/compare/v2.17.1...v2.18.0
[2.12.0]: https://github.com/mausa-ai/neosian/compare/v2.11.1...v2.12.0
[2.11.1]: https://github.com/mausa-ai/neosian/compare/v2.11.0...v2.11.1
[2.11.0]: https://github.com/mausa-ai/neosian/compare/v2.10.0...v2.11.0
[2.10.0]: https://github.com/mausa-ai/neosian/compare/v2.9.0...v2.10.0
[2.9.0]: https://github.com/mausa-ai/neosian/compare/v2.8.0...v2.9.0
[2.8.0]: https://github.com/mausa-ai/neosian/compare/v2.7.0...v2.8.0
[1.13.0]: https://github.com/mausa-ai/neosian/compare/v1.12.2...v1.13.0
[1.12.2]: https://github.com/mausa-ai/neosian/compare/v1.12.1...v1.12.2
[1.12.1]: https://github.com/mausa-ai/neosian/compare/v1.12.0...v1.12.1
[1.12.0]: https://github.com/mausa-ai/neosian/compare/v1.11.0...v1.12.0
[1.11.0]: https://github.com/mausa-ai/neosian/compare/v1.10.0...v1.11.0
[1.10.0]: https://github.com/mausa-ai/neosian/compare/v1.9.0...v1.10.0
[1.9.0]: https://github.com/mausa-ai/neosian/compare/v1.8.0...v1.9.0
[1.8.0]: https://github.com/mausa-ai/neosian/compare/v1.7.0...v1.8.0
[1.7.0]: https://github.com/mausa-ai/neosian/compare/v1.6.0...v1.7.0
[1.6.0]: https://github.com/mausa-ai/neosian/compare/v1.5.0...v1.6.0
[1.5.0]: https://github.com/mausa-ai/neosian/compare/v1.4.0...v1.5.0
[1.4.0]: https://github.com/mausa-ai/neosian/compare/v1.3.0...v1.4.0
[1.3.0]: https://github.com/mausa-ai/neosian/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/mausa-ai/neosian/compare/v1.1.1...v1.2.0
[1.1.1]: https://github.com/mausa-ai/neosian/compare/v1.1.0...v1.1.1
[1.1.0]: https://github.com/mausa-ai/neosian/compare/v1.0.3...v1.1.0
[1.0.3]: https://github.com/mausa-ai/neosian/compare/v1.0.2...v1.0.3
[1.0.2]: https://github.com/mausa-ai/neosian/compare/v1.0.1...v1.0.2
[1.0.1]: https://github.com/mausa-ai/neosian/compare/v1.0.0...v1.0.1
[1.0.0]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc21...v1.0.0
[1.0.0rc21]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc20...v1.0.0rc21
[1.0.0rc20]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc19...v1.0.0rc20
[1.0.0rc19]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc18...v1.0.0rc19
[1.0.0rc18]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc17...v1.0.0rc18
[1.0.0rc17]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc16...v1.0.0rc17
[1.0.0rc16]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc15...v1.0.0rc16
[1.0.0rc15]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc14...v1.0.0rc15
[1.0.0rc14]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc13...v1.0.0rc14
[1.0.0rc13]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc12...v1.0.0rc13
[1.0.0rc12]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc11...v1.0.0rc12
[1.0.0rc11]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc10...v1.0.0rc11
[1.0.0rc10]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc9...v1.0.0rc10
[1.0.0rc9]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc8...v1.0.0rc9
[1.0.0rc8]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc7...v1.0.0rc8
[1.0.0rc7]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc6...v1.0.0rc7
[1.0.0rc6]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc5...v1.0.0rc6
[1.0.0rc5]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc4...v1.0.0rc5
[1.0.0rc4]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc3...v1.0.0rc4
[1.0.0rc3]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc2...v1.0.0rc3
[1.0.0rc2]: https://github.com/mausa-ai/neosian/compare/v1.0.0rc1...v1.0.0rc2
[1.0.0rc1]: https://github.com/mausa-ai/neosian/compare/v0.90.0...v1.0.0rc1
[0.90.0]: https://github.com/mausa-ai/neosian/compare/v0.89.0...v0.90.0
[0.89.0]: https://github.com/mausa-ai/neosian/compare/v0.88.0...v0.89.0
[0.88.0]: https://github.com/mausa-ai/neosian/compare/v0.87.0...v0.88.0
[0.87.0]: https://github.com/mausa-ai/neosian/compare/v0.86.0...v0.87.0
[0.86.0]: https://github.com/mausa-ai/neosian/compare/v0.85.0...v0.86.0
[0.85.0]: https://github.com/mausa-ai/neosian/compare/v0.84.0...v0.85.0
[0.84.0]: https://github.com/mausa-ai/neosian/compare/v0.83.2...v0.84.0
[0.83.2]: https://github.com/mausa-ai/neosian/compare/v0.83.1...v0.83.2
[0.83.1]: https://github.com/mausa-ai/neosian/compare/v0.83.0...v0.83.1
[0.83.0]: https://github.com/mausa-ai/neosian/compare/v0.82.1...v0.83.0
[0.82.1]: https://github.com/mausa-ai/neosian/compare/v0.82.0...v0.82.1
[0.82.0]: https://github.com/mausa-ai/neosian/compare/v0.81.0...v0.82.0
[0.81.0]: https://github.com/mausa-ai/neosian/compare/v0.80.0...v0.81.0
[0.80.0]: https://github.com/mausa-ai/neosian/compare/v0.79.0...v0.80.0
[0.79.0]: https://github.com/mausa-ai/neosian/compare/v0.78.0...v0.79.0
[0.78.0]: https://github.com/mausa-ai/neosian/compare/v0.77.0...v0.78.0
[0.77.0]: https://github.com/mausa-ai/neosian/compare/v0.76.0...v0.77.0
[0.76.0]: https://github.com/mausa-ai/neosian/compare/v0.75.0...v0.76.0
[0.75.0]: https://github.com/mausa-ai/neosian/compare/v0.74.0...v0.75.0
[0.74.0]: https://github.com/mausa-ai/neosian/compare/v0.73.0...v0.74.0
[0.73.0]: https://github.com/mausa-ai/neosian/compare/v0.72.0...v0.73.0
[0.72.0]: https://github.com/mausa-ai/neosian/compare/v0.71.0...v0.72.0
[0.71.0]: https://github.com/mausa-ai/neosian/compare/v0.70.0...v0.71.0
[0.70.0]: https://github.com/mausa-ai/neosian/compare/v0.69.0...v0.70.0
[0.69.0]: https://github.com/mausa-ai/neosian/compare/v0.68.0...v0.69.0
[0.68.0]: https://github.com/mausa-ai/neosian/compare/v0.67.0...v0.68.0
[0.67.0]: https://github.com/mausa-ai/neosian/compare/v0.66.0...v0.67.0
[0.66.0]: https://github.com/mausa-ai/neosian/compare/v0.65.0...v0.66.0
[0.65.0]: https://github.com/mausa-ai/neosian/compare/v0.64.0...v0.65.0
[0.64.0]: https://github.com/mausa-ai/neosian/compare/v0.63.0...v0.64.0
[0.63.0]: https://github.com/mausa-ai/neosian/compare/v0.62.0...v0.63.0
[0.62.0]: https://github.com/mausa-ai/neosian/compare/v0.61.0...v0.62.0
[0.61.0]: https://github.com/mausa-ai/neosian/compare/v0.60.0...v0.61.0
[0.60.0]: https://github.com/mausa-ai/neosian/compare/v0.58.0...v0.60.0
[0.58.0]: https://github.com/mausa-ai/neosian/compare/v0.57.0...v0.58.0
[0.57.0]: https://github.com/mausa-ai/neosian/compare/v0.56.0...v0.57.0
[0.56.0]: https://github.com/mausa-ai/neosian/compare/v0.55.0...v0.56.0
[0.55.0]: https://github.com/mausa-ai/neosian/compare/v0.54.0...v0.55.0
[0.54.0]: https://github.com/mausa-ai/neosian/releases/tag/v0.54.0
