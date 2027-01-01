// Lets the person direct this session from their neosian page as well. The
// process it runs, `neosian remote attach`, holds the connection; this module
// tells it what the session does and carries out what the person sent. The one
// way in is the pipe from that process. Claude Code owns the turn, the question
// and every permission: this only brings the person's answer to it.
const AGENT = 'claude-code';
const OWN = 'neosian-remote'; // This plugin's name, on the prompts it submits.
const NEXT = ['clear', 'resume', 'fork']; // SessionStart sources that follow in the same process.
const READ = ['prompt', 'delivery']; // How a prompt comes into the conversation.
const PERSON = ['composer', 'bridge']; // Where the person's own prompts come from.
// Built-in commands that end by themselves. Another may open a panel, which only the terminal closes.
const ENDS = ['clear', 'compact', 'context', 'init', 'review', 'security-review'];
const COMMAND = /^\/([^\s/]*)(?:\s+([^]*))?$/; // Not a path.
const SHOWN = 8000; // The process shortens what the page shows; this only spares the pipe.
const LARGEST = 28e6; // Characters of one picture. The process takes no larger one.
const MANY = 10; // Of what was attached to one prompt.
const PIECE = 250; // How often what Claude says is passed on, in milliseconds.
const SOON = 2000; // A process that ended by accident is started again after this,
const AGAIN = 60000; // and after this when it does not last.
const TRIES = 5;
const BEFORE = 400; // How many messages from before the page can read, where nothing is recorded,
const MOST = 1 << 20; // and how much of them.

let interactive = false;
let folder = '';
let neosian = ''; // Where setup found the binary.
let life = 0; // Counts conversations: a process of an earlier one ends itself.
let child;
let early; // What is said before the process is there.
let sending = Promise.resolve();
let tries = 0;
let turn = null;
let model = '';
let step = '';
let words = '';
let paced = false;
const asks = new Map(); // What Claude Code asks now, and how to answer it.
let later = []; // The page's prompts that Claude Code has not begun.
let typed = []; // What came from elsewhere while it worked, and is not read yet.
const given = new Set(); // The files that the person gave with a prompt of the page.

function tell($, event) {
  if (early) { early.push(event); return; }
  const token = child;
  if (token === undefined) return;
  // One after the other, or the page would show them in another order.
  sending = sending.then(() => $.process.send({ token, text: JSON.stringify(event) + '\n' })).catch(() => {});
}

function flush($) {
  if (!words) return;
  const add = words;
  words = '';
  tell($, { kind: 'text', step, add });
}

const shorter = text => (text.length > SHOWN ? text.slice(0, SHOWN) : text);
const strings = (...all) => all.find(one => typeof one === 'string' && one !== '');

/** A file of the project by its name there; any other by its whole path. */
function named(path) {
  const inside = typeof path === 'string' && path.startsWith(folder + '/') && !path.includes('/../');
  return inside ? path.slice(folder.length + 1) : path;
}

/** What a call does, in few words, for the list of steps. */
function detail(input) {
  return shorter(strings(input.command, named(input.file_path), input.url, input.pattern, input.query,
    input.questions?.[0]?.question, input.description) ?? '');
}

function output(result) {
  if (typeof result?.deny === 'string') return shorter(result.deny);
  if (typeof result?.text === 'string') return shorter(result.text);
  const inner = result?.result;
  if (typeof inner === 'string') return shorter(inner);
  return shorter([inner?.stdout, inner?.stderr].filter(one => typeof one === 'string' && one).join('\n'));
}

/** The pictures that a call gave the agent, as base64: a file it read, or parts of a server's. */
function pictures(result) {
  const inner = result?.result;
  const parts = Array.isArray(inner) ? inner : Array.isArray(inner?.content) ? inner.content : [];
  const found = inner?.type === 'image' ? [inner.file?.base64] : parts.map(one => (one?.type === 'image' ? one.source?.data ?? one.data : null));
  return found.filter(one => typeof one === 'string' && one !== '' && one.length <= LARGEST);
}

/** What else a call was given. What is off is as if it were not there. */
function others(rest) {
  return Object.entries(rest).filter(([, value]) => value !== false).map(([key, value]) => `${key}: ${JSON.stringify(value)}`).join(', ');
}

/** Everything the person has to see before they say yes: nothing of it is left out. */
function question(tool, input) {
  const { description, ...rest } = input;
  const take = key => { const value = rest[key]; delete rest[key]; return value; };
  const text = value => (typeof value === 'string' ? value : undefined);
  const asked = { kind: 'ask', tool, detail: '', before: null, change: null, more: '',
    why: text(description) ?? '', plan: false, questions: null };
  if (Array.isArray(rest.questions)) {
    asked.questions = take('questions').map(one => ({ question: String(one.question), multiSelect: one.multiSelect === true,
      options: (one.options ?? []).map(({ label, description: means }) => ({ label: String(label), description: text(means) })) }));
    return { ...asked, more: others(rest) };
  }
  if (text(rest.plan) !== undefined) return { ...asked, plan: true, detail: take('plan'), more: others(rest) };
  const main = ['command', 'file_path', 'url'].find(key => text(rest[key]) !== undefined);
  if (!main) return { ...asked, detail: JSON.stringify(rest, null, 2) };
  asked.detail = main === 'file_path' ? named(take(main)) : take(main);
  asked.before = text(rest.old_string) === undefined ? null : take('old_string');
  const change = ['new_string', 'content', 'new_source'].find(key => text(rest[key]) !== undefined);
  asked.change = change ? take(change) : null;
  asked.more = others(rest);
  return asked;
}

/** What was said before this began. The process has it in memory alone. */
async function earlier($) {
  const all = [];
  let read;
  try { read = await $.session.messages({ last: BEFORE }); } catch { return all; }
  if (!Array.isArray(read)) return all;
  for (const { role, text, toolUses = [] } of read) {
    if (text) all.push({ from: role === 'user' ? 'terminal' : 'agent', text: shorter(text) });
    for (const { tool, input, text: gave, isError } of toolUses) {
      all.push({ tool, detail: detail(input ?? {}), output: (gave ?? '').slice(0, SHOWN / 4), ok: !isError });
    }
  }
  let left = MOST;
  const from = all.findLastIndex(one => { left -= JSON.stringify(one).length; return left < 0; });
  return all.slice(from + 1);
}

const same = (one, other) => JSON.stringify(one) === JSON.stringify(other);

/** One question is over. Whoever comes first says how; the other finds it gone. */
function settle($, id, by, allow, given, decision) {
  const ask = asks.get(id);
  if (!ask) return;
  asks.delete(id);
  tell($, { kind: 'answered', id, by, allow, answers: given ? Object.values(given).map(String) : null });
  ask.resolve(decision);
}

/** A call that runs or ended was answered, if not on the page then at the terminal. */
function elsewhere($, e) {
  for (const [id, { tool, input }] of asks) {
    if (tool !== e.tool || !Object.keys(input).every(key => same(input[key], e[key]))) continue;
    settle($, id, 'elsewhere', null, null, null);
    return; // Two calls of the same are asked for one by one.
  }
}

/** Claude Code lets go of a hook after some seconds of its own time, and a person
 * answers in theirs. Time in a call to Claude Code is not the hook's own, so while
 * the answer is awaited it reads from a process that says nothing. */
async function patiently($, decided) {
  let token;
  try {
    ({ token } = await $.process.open({ argv: [neosian, 'remote', 'hold'] }));
    void $.process.read({ token }).catch(() => {});
  } catch { /* Then the answer counts for as long as the hook lasts. */ }
  const decision = await decided;
  if (token !== undefined) void $.process.close({ token }).catch(() => {});
  return decision;
}

function answer($, told) {
  const ask = asks.get(told.id);
  if (!ask) return;
  const allow = told.allow === true;
  const given = allow && told.answers && typeof told.answers === 'object' ? told.answers : null;
  let decision = { behavior: 'allow' };
  if (!allow) decision = { behavior: 'deny', message: told.message };
  else if (given) decision.updatedInput = { ...ask.input, answers: given };
  settle($, told.id, 'remote', allow, given, decision);
}

function prompt($, { id, text, files, now }) {
  for (const path of Array.isArray(files) ? files : []) given.add(path);
  const waits = turn !== null || later.length > 0;
  later.push({ id, text });
  tell($, { kind: 'said', id, text, from: 'remote', later: waits });
  const refused = why => {
    later = later.filter(one => one.id !== id);
    tell($, { kind: 'refused', id, why: String(why?.message ?? why) });
  };
  const [found, name, args] = COMMAND.exec(text) ?? [];
  if (found) { command($, id, name, args ?? '', waits).catch(refused); return; }
  // The person wrote it, so the agent reads it as the person's words. One that is to go in
  // `now` comes into the turn that runs, after its step; any other waits until that is over.
  Promise.resolve($.prompt.submit({ text, asUser: true, ...(now === true && { wait: false }) }))
    .then(result => { if (result?.drop !== undefined) refused(result.drop); }, refused);
}

/** What begins with a slash is a command, as it is at the terminal. */
async function command($, id, name, args, waits) {
  const known = (await $.command.list()).find(one => one.name === name);
  if (!known) throw new Error('unknown');
  if (known.source === 'builtin' && !ENDS.includes(name)) throw new Error('terminal');
  if (!waits) tell($, { kind: 'start', begun: id });
  const result = await $.command.run({ command: name, args });
  ended($, result, id);
  // One for the agent begins a turn now. One that did nothing at all has ended too.
  $.clock.after(PIECE * 8, () => { if (later.some(one => one.id === id)) ended($, { text: '' }, id); });
}

/** What a command showed, when it is over without the agent. */
function ended($, result, id) {
  const shown = result?.text ?? result?.context?.join('\n\n');
  if (turn !== null || shown === undefined) return;
  if (!id || !begins($, one => one.id === id)) tell($, { kind: 'start', begun: null });
  if (shown) tell($, { kind: 'text', step: crypto.randomUUID(), add: shorter(shown) });
  tell($, { kind: 'end', stopped: false });
}

/** A prompt of the page begins, if it is one of them. */
function begins($, is) {
  const place = later.findIndex(is);
  if (place >= 0) tell($, { kind: 'start', begun: later.splice(place, 1)[0].id });
  return place >= 0;
}

/** The agent read what did not come from the page. */
function reads($, { text, from, with: all }) {
  for (const { of, data } of all ?? []) if (data) tell($, { kind: 'picture', of, data });
  const named = all?.length ? { with: all.map(({ of, name }) => ({ of, name })) } : {};
  tell($, { kind: 'said', id: null, text: shorter(text), from, later: false, ...named });
}

/** What the person attached elsewhere, at the terminal or in the app of Claude Code. */
async function attached($, all) {
  if (!Array.isArray(all) || child === undefined) return [];
  return Promise.all(all.slice(0, MANY).map(async ({ id, type, filename }) => ({
    of: crypto.randomUUID(), name: filename ?? '', data: type === 'image' && id ? await bytes($, id) : undefined,
  })));
}

/** One attached picture as base64. Whoever reads the page sees its name without it. */
async function bytes($, id) {
  let data = '';
  try {
    for (let offset = 0; offset !== undefined;) {
      const part = await $.prompt.media({ id, offset });
      // Every part but the last is whole base64, so they can stand behind each other.
      if (typeof part?.base64 !== 'string' || data.endsWith('=')) return undefined;
      data += part.base64;
      if (data.length > LARGEST || !(part.next === undefined || part.next > offset)) return undefined;
      offset = part.next;
    }
  } catch { return undefined; }
  return data;
}

function hear($, line) {
  let told;
  try { told = JSON.parse(line); } catch { return true; }
  if (told.event === 'stopped') return false; // Something only the person can change.
  if ('status' in told) $.ui.status(told.status ?? undefined); // None while it is off.
  if (told.do === 'prompt') prompt($, told);
  if (told.do === 'answer') answer($, told);
  if (told.do === 'stop' && turn !== null) Promise.resolve($.turn.abort({ turnId: turn })).catch(() => {});
  return true;
}

/** The next process knows nothing of these prompts. */
function forget($) {
  later = [];
  typed = [];
  given.clear();
  $.ui.status(undefined);
}

/** Nobody will answer here any more, so what is open is the terminal's alone. */
function release($) {
  for (const { resolve } of asks.values()) resolve(null);
  asks.clear();
  forget($);
}

async function close($) {
  const token = child;
  child = undefined;
  early = undefined;
  if (token === undefined) return;
  release($);
  try { await $.process.close({ token }); } catch { /* It ended by itself. */ }
}

async function attach($, id, open = false) {
  const mine = ++life;
  await close($);
  if (!open && asks.size) release($); // What an earlier conversation asked is over.
  if (!/^[A-Za-z0-9_-]{1,128}$/.test(id)) return;
  let again = false;
  const began = Date.now();
  early = [];
  model = '';
  if (turn !== null) early.push({ kind: 'start', begun: null });
  for (const [ask, { tool, input }] of asks) early.push({ ...question(tool, input), id: ask });
  try {
    ({ neosian } = JSON.parse(await $.fs.read($.plugin.root + '/bridge.json')));
    if (typeof neosian !== 'string' || !neosian) throw new Error('no neosian');
    const all = await earlier($);
    if (mine !== life) return;
    if (all.length) early.unshift({ kind: 'before', all });
    const { token } = await $.process.open({
      argv: [neosian, 'remote', 'attach', '--agent', AGENT, '--session', id, '--folder', folder] });
    if (mine !== life) { await $.process.close({ token }); return; }
    child = token;
    again = true;
    const before = early ?? [];
    early = undefined;
    for (const event of before) tell($, event);
    let rest = '';
    for (;;) {
      const piece = await $.process.read({ token });
      if (mine !== life || piece.exit) break;
      if (piece.stream !== 'stdout' || typeof piece.text !== 'string') continue;
      const lines = (rest + piece.text).split('\n');
      rest = lines.pop() ?? '';
      for (const line of lines) if (!hear($, line)) again = false;
    }
  } catch { /* One that cannot start, as on an older Claude Code, is not tried again. */ }
  if (mine !== life) return;
  child = undefined;
  early = undefined;
  if (Date.now() - began > AGAIN) tries = 0;
  if (!again || tries >= TRIES) { release($); return; }
  // What is open stays the terminal's meanwhile, and is on the page again after.
  forget($);
  tries += 1;
  $.clock.after(tries === 1 ? SOON : AGAIN, () => { if (mine === life) void attach($, id, true); });
}

export function register(on) {
  on('session.start', async ($, e, next) => {
    interactive = e.isInteractive;
    folder = e.cwd;
    turn = null;
    if (interactive) void attach($, await $.session.id());
    return next(e);
  });

  // /clear and a resume start another conversation in the same process.
  on('classic.SessionStart', async ($, e, next) => {
    if (interactive && NEXT.includes(e.source) && typeof e.session_id === 'string') {
      turn = null;
      tries = 0;
      void attach($, e.session_id);
    }
    return next(e);
  });

  // Claude Code does not raise this for what this plugin submits.
  on('prompt.submit', async ($, e, next) => {
    const { kind } = e.origin ?? {};
    // What nobody wrote and nobody named, such as an idle notice, is no news.
    if (typeof e.text === 'string' && (e.text || e.attachments?.length) && !(e.isMeta && kind === 'unclassified')) {
      // Claude Code gives them out only now.
      const said = { text: e.text, from: PERSON.includes(kind) ? 'terminal' : 'other', with: await attached($, e.attachments) };
      if (e.turnId !== undefined) typed.push(said);
      else { typed = []; reads($, said); } // Nothing waited, or this would too.
    }
    return next(e);
  });

  // A prompt comes into the conversation: now it is read, if it ever is. Several
  // that waited can begin one turn together.
  on('session.append', async ($, e, next) => {
    if ((typed.length || later.length) && !e.agentId && READ.includes(e.door)) {
      const row = e.message.content.map(({ text }) => text ?? '').join('');
      if (e.origin?.kind === 'plugin' && e.origin.name === OWN) begins($, ({ text }) => row.includes(text));
      const read = typed.filter(({ text }) => row.includes(text.startsWith('/') ? text.split(/\s/)[0] : text));
      typed = typed.filter(one => !read.includes(one));
      for (const said of read) reads($, said);
    }
    return next(e);
  });

  on('turn.start', async ($, e, next) => {
    if (!e.agentId) {
      turn = e.turnId;
      const [, name] = /<command-name>(.*?)<\/command-name>/.exec(e.text) ?? [];
      if (!name || !begins($, ({ text }) => text.split(/\s/)[0] === name)) tell($, { kind: 'start', begun: null });
    }
    return next(e);
  });

  // A command that the person gave at the terminal.
  on('command.run', async ($, e, next) => {
    const shown = PERSON.includes(e.origin?.kind) && turn === null;
    if (shown) tell($, { kind: 'said', id: null, text: shorter(`/${e.command} ${e.args}`.trim()), from: 'terminal', later: false });
    const result = await next(e);
    if (shown) ended($, result);
    return result;
  });

  on('turn.step', async function* ($, e, next) {
    const pieces = next(e);
    if (e.agentId) return yield* pieces;
    flush($);
    step = `${e.turnId}:${e.index}`;
    if (e.model !== model) {
      model = e.model;
      tell($, { kind: 'model', model });
    }
    for (;;) {
      const piece = await pieces.next();
      if (piece.done) {
        flush($);
        return piece.value;
      }
      if (piece.value.kind === 'text') {
        words += piece.value.text;
        if (!paced) {
          paced = true;
          $.clock.after(PIECE, () => { paced = false; flush($); });
        }
      }
      yield piece.value;
    }
  });

  on('turn.complete', async ($, e, next) => {
    const result = await next(e);
    if (!e.agentId) {
      turn = null;
      flush($);
      for (const id of [...asks.keys()]) settle($, id, 'elsewhere', null, null, null);
      const failed = ['error', 'refusal'].includes(e.reason) ? shorter(e.answer || e.reason) : undefined;
      tell($, { kind: 'end', stopped: e.isAborted === true, failed });
    }
    return result;
  });

  // The person's own hooks and settings come first. Only what Claude Code then
  // still asks at the terminal is asked on the page too.
  on('classic.PermissionRequest', async ($, e, next) => {
    const own = await next(e);
    if (child === undefined || own?.decision) return own;
    const input = e.tool_input && typeof e.tool_input === 'object' ? e.tool_input : {};
    // The person gave this very file to this agent, so they are not asked whether it may read it.
    if (e.tool_name === 'Read' && given.has(input.file_path)) return { ...own, decision: { behavior: 'allow' } };
    const id = crypto.randomUUID();
    const decided = new Promise(resolve => {
      asks.set(id, { tool: e.tool_name, input, resolve });
      flush($);
      tell($, { ...question(e.tool_name, input), id });
    });
    // Once Claude Code waits no more, an answer on the page would do nothing.
    next.signal?.addEventListener('abort', () => settle($, id, 'elsewhere', null, null, null));
    const decision = await patiently($, decided);
    return decision ? { ...own, decision } : own;
  });

  // Only an allowed call gets here, whoever allowed it.
  on('tool.run', async ($, e, next) => {
    elsewhere($, e);
    return next(e);
  });

  on('tool.call', async ($, e, next) => {
    if (child === undefined) return next(e);
    const id = e.tool_use_id ?? crypto.randomUUID();
    const shown = !e.agentId;
    if (shown) {
      flush($);
      tell($, { kind: 'tool', id, tool: e.tool, detail: detail(e) });
    }
    let done = { ok: false, output: '' };
    let seen = [];
    try {
      const result = await next(e);
      done = { ok: !result?.deny && !result?.isError, output: output(result) };
      if (shown && !result?.deny) seen = pictures(result);
      return result;
    } finally {
      elsewhere($, e);
      for (const data of seen) tell($, { kind: 'picture', of: id, data });
      if (shown) tell($, { kind: 'done', id, ...done });
    }
  });

  on('session.end', async ($, e, next) => {
    life += 1;
    await close($);
    return next(e);
  });
}
