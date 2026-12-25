# neosian chat notices

This plugin uses the standard Claude Code mod API. `neosian setup --client
claude-code --write` and `neosian chat connect` install it on a machine whose
account has chats. It needs Claude Code 2.1.358 or later.

While an interactive session is open, the plugin runs `neosian chat wait` for
it. That process holds one connection to the host you are signed in to and ends
with the session. When a message arrives for the session, the plugin passes on
a notice: who wrote and in which chat, never what was written. The agent reads
the message itself, with the `chat` tool.

A session that was just opened or resumed may still be connecting its tools. The
plugin holds the notice until neosian's are there.

A session that is busy gets its notices when the turn is over, one for each
chat. Whether a contact's message may start a turn is your choice for each
contact, in the web app under Contacts. When it may not, the session shows a
short on-screen note and nothing is sent to the model.

The plugin also names the session in the `chat` tool's calls when the agent
leaves it out, so that answers come back to the same session. It reads no
conversation content. Turn it off with `/plugin` in Claude Code.
