// Listens for chat messages while an interactive session is open, and hands
// each notice to the conversation once it is idle. The process and its
// connection belong to `neosian chat wait`; the turn belongs to Claude Code.
// A notice says who wrote and where. The message itself is read by the agent
// through neosian's tool, which marks it as someone else's words.
const SERVER = 'neosian';
const ANY_TOOL = /^mcp__neosian[\w-]*__chat$/; // An older registration has another server name.
const NAMING = /^mcp__neosian[\w-]*__(chat|board|messages)$/; // Every tool that is told who calls.
const NOTICE = '[neosian chat]';
const AGAIN = 60000; // A listener that ended by accident is started once more after this.
const TRIES = 5;
const NEXT = ['clear', 'resume', 'fork']; // SessionStart sources that follow in the same process.
const DOES = { busy: 'working', waiting: 'waiting', idle: 'idle' }; // Claude Code's words and neosian's.

let interactive = false;
let busy = false;
let does = DOES.idle; // A session starts idle, which Claude Code does not say.
let life = 0; // Counts conversations: a listener of an earlier one ends itself.
let child;
let identity = ''; // What neosian calls this session, from the listener.
let tries = 0;
let transcript = ''; // Says which session this one goes on from, once a turn was written.
let deaf = ''; // The conversation that is told nothing, because it has no chat tool.
const waiting = new Map(); // One notice for each chat, kept while a turn runs.

function lines(state, text) {
  const all = (state.rest + text).split('\n');
  state.rest = all.pop() ?? '';
  if (state.rest.length > 65536) state.rest = '';
  return all;
}

function event(line) {
  try {
    const value = JSON.parse(line);
    return value && typeof value.event === 'string' ? value : null;
  } catch { return null; }
}

// A session that was just opened or resumed can start a turn before its servers
// are connected. The agent would then have no tool to read the message with.
async function toolsReady($) {
  try { await $.mcp.connect(SERVER); } catch { /* The turn starts either way. */ }
}

// A session that was open before this machine could read chats keeps its older
// neosian server until it restarts. Telling it would only cost a turn.
async function canRead($) {
  await toolsReady($);
  try { return (await $.tool.list()).some(tool => ANY_TOOL.test(tool.name)); } catch { return true; }
}

async function deliver($) {
  if (busy || waiting.size === 0) return;
  await toolsReady($);
  if (busy || waiting.size === 0) return; // A turn began, or another call took them.
  const text = [...waiting.values()].join('\n\n');
  waiting.clear();
  // Not awaited: it settles only when the turn it starts is over.
  Promise.resolve($.prompt.submit({ text })).catch(() => {});
}

// A reminder starts a turn only now. Kept for later, another session would do
// the work meanwhile: neosian offers it again to whichever is idle.
async function remind($, notice) {
  if (busy) return;
  await toolsReady($);
  if (!busy) Promise.resolve($.prompt.submit({ text: notice })).catch(() => {});
}

function hear($, told) {
  if (told.event === 'ready') {
    identity = typeof told.session === 'string' ? told.session : '';
    tries = 0;
  } else if (told.event === 'message' && typeof told.notice === 'string') {
    if (told.wake === true) {
      waiting.set(told.chat, told.notice);
      void deliver($);
    } else {
      $.ui.toast(typeof told.name === 'string' ? `New neosian message from ${told.name}` : 'New neosian message');
    }
  }
  if (told.event === 'reminder' && typeof told.notice === 'string') void remind($, told.notice);
  return told.event !== 'stopped'; // Something only a person can change.
}

// A word for what the session does, or an empty line when it is used.
function tell($, text) {
  const token = child;
  if (token !== undefined) $.process.send({ token, text: text + '\n' }).catch(() => {});
}

function origin($) {
  if (transcript) tell($, 'transcript ' + transcript);
}

async function close($) {
  const token = child;
  child = undefined;
  if (token !== undefined) try { await $.process.close({ token }); } catch { /* It ended by itself. */ }
}

async function listen($, id) {
  const mine = ++life;
  await close($);
  identity = '';
  waiting.clear();
  if (!/^[A-Za-z0-9_-]{1,128}$/.test(id)) return;
  const reads = await canRead($);
  if (mine !== life) return;
  deaf = reads ? '' : id;
  if (deaf) return;
  let again = false;
  try {
    const { neosian } = JSON.parse(await $.fs.read($.plugin.root + '/bridge.json'));
    if (typeof neosian !== 'string' || !neosian) return;
    const { token } = await $.process.open({
      argv: [neosian, 'chat', 'wait', '--attached', '--agent', 'claude-code', '--session', id] });
    if (mine !== life) { await $.process.close({ token }); return; }
    child = token;
    again = true;
    tell($, does);
    origin($);
    const state = { rest: '' };
    for (;;) {
      const piece = await $.process.read({ token });
      if (mine !== life || piece.exit) break;
      if (piece.stream !== 'stdout' || typeof piece.text !== 'string') continue;
      for (const line of lines(state, piece.text)) {
        const told = event(line);
        if (told && !hear($, told)) again = false;
      }
    }
  } catch { /* One that cannot start, as on an older Claude Code, is not tried again. */ }
  if (mine !== life) return;
  child = undefined;
  if (again && tries < TRIES) {
    tries += 1;
    $.clock.after(AGAIN, () => { if (mine === life) void listen($, id); });
  }
}

export function register(on) {
  on('session.start', async ($, e, next) => {
    interactive = e.isInteractive;
    busy = false;
    if (interactive) void listen($, await $.session.id());
    return next(e);
  });

  // /clear and a resume start another conversation in the same process.
  on('classic.SessionStart', async ($, e, next) => {
    const path = typeof e.transcript_path === 'string' ? e.transcript_path : '';
    transcript = /[\r\n]/.test(path) ? '' : path;
    if (interactive && NEXT.includes(e.source) && typeof e.session_id === 'string') {
      busy = false;
      tries = 0;
      void listen($, e.session_id);
    }
    return next(e);
  });

  // A closed session is resumed with the notice as its prompt.
  on('prompt.submit', async ($, e, next) => {
    if (typeof e.text === 'string' && e.text.includes(NOTICE)) await toolsReady($);
    return next(e);
  });

  on('session.state', async ($, e, next) => {
    does = DOES[e.status] ?? does;
    tell($, does);
    return next(e);
  });

  on('turn.start', async ($, e, next) => {
    if (!e.agentId) {
      busy = true;
      tell($, ''); // The host sends a new chat to the session used last.
    }
    return next(e);
  });

  on('turn.complete', async ($, e, next) => {
    const result = await next(e);
    if (!e.agentId) {
      busy = false;
      origin($);
      if (deaf) void listen($, deaf); // The tool may be there by now.
      else void deliver($);
    }
    return result;
  });

  // Answers come back to the session a message names, and what a turn may do
  // rests on that name. So it is always the one that listens here, whatever
  // the agent was told to write.
  on('tool.call', { tool: NAMING }, async ($, e, next) => {
    const told = waiting.get(e.chat);
    const result = await next(identity ? { ...e, session: identity } : e);
    if (!ANY_TOOL.test(e.tool)) return result;
    // A read of the chat's latest showed what the notice was about, unless it
    // failed or another message arrived meanwhile.
    const failed = !result || result.isError || result.deny !== undefined;
    const seen = e.command === 'read' && !e.before && !failed;
    if (seen && waiting.get(e.chat) === told) waiting.delete(e.chat);
    return result;
  });

  on('session.end', async ($, e, next) => {
    life += 1;
    deaf = '';
    identity = '';
    waiting.clear();
    await close($);
    return next(e);
  });
}
