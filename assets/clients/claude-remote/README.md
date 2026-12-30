# neosian remote control

This plugin uses the standard Claude Code mod API. `neosian login` installs it
with remote control, and `neosian logout` takes it out. While remote control is
off for this computer, nothing comes through it. It needs Claude Code 2.1.358 or
later.

While an interactive session is open, the plugin runs `neosian remote attach`
for it and tells that process what the session does. The process ends with the
session, writes no file, and gives out only what your signed-in page asks for.

What you write on the page enters the session as your own prompt. When Claude
Code asks whether it may do something, it asks at the terminal and on the page,
and the first answer counts. The plugin allows nothing by itself, and nothing
is allowed when the page or the connection is gone.

A session's status line says that remote control is on, and when somebody
watches. No message, tool or other program can write through this plugin: it
listens only to the process it started.
