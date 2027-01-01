// Execute the shipped remote control of OpenCode and Pi against doubles of their
// hosts and a process that says what the test tells it, without either client, a
// neosian binary or a network: node --test tests/clients/remote_sessions.mjs
import assert from 'node:assert/strict';
import { appendFileSync, readFileSync } from 'node:fs';
import { chmod, cp, mkdir, mkdtemp, readFile, realpath, rm, writeFile } from 'node:fs/promises';
import { stripTypeScriptTypes } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { pathToFileURL } from 'node:url';

const assets = new URL('../../assets/clients/', import.meta.url);
const root = await realpath(await mkdtemp(join(tmpdir(), 'neosian-remote-sessions-')));
const open = []; // Closed at the end, also when a test failed.
after(async () => {
  for (const close of open) close();
  await rm(root, { recursive: true, force: true });
});

// The double prints each line put into its session's file, and keeps what it was
// told. It ends when it is told to, as one does whose computer went to sleep.
const binary = join(root, 'neosian');
await writeFile(binary, `#!${process.execPath}
const fs = require('node:fs');
const session = process.argv[process.argv.indexOf('--session') + 1];
const at = name => ${JSON.stringify(root)} + '/' + session + '.' + name;
const keep = value => fs.appendFileSync(at('log'), value);
const size = () => (fs.existsSync(at('say')) ? fs.readFileSync(at('say'), 'utf8').length : 0);
let seen = fs.existsSync(at('log')) ? size() : 0;
keep(JSON.stringify({ argv: process.argv.slice(2) }) + '\\n');
process.stdin.setEncoding('utf8');
process.stdin.on('data', keep);
process.stdin.on('end', () => { keep('{"ended":true}\\n'); process.exit(0); });
setInterval(() => {
  const text = fs.existsSync(at('say')) ? fs.readFileSync(at('say'), 'utf8').slice(seen) : '';
  seen += text.length;
  if (text.includes('dies')) process.exit(1);
  if (text) process.stdout.write(text);
}, 5);
`);
await chmod(binary, 0o755);

const pause = ms => new Promise(resolve => setTimeout(resolve, ms));
const say = (session, value) => appendFileSync(join(root, session + '.say'), JSON.stringify(value) + '\n');
const log = session => {
  try { return readFileSync(join(root, session + '.log'), 'utf8').trim().split('\n').map(line => JSON.parse(line)); } catch { return []; }
};
const until = async (check, what) => {
  for (let turn = 0; turn < 900; turn += 1) {
    const found = await check();
    if (found) return found;
    await pause(5);
  }
  return assert.fail(`never: ${what}`);
};
/** What the process was told since the last look, once `kind` is among it. */
const looks = new Map();
const told = async (session, kind) => {
  const from = looks.get(session) ?? 0;
  const news = await until(() => {
    const all = log(session).slice(from);
    return all.some(one => one.kind === kind || one[kind]) && all;
  }, `${kind} for ${session}`);
  looks.set(session, from + news.length);
  return news;
};
const nothing = async session => {
  await pause(60);
  const news = log(session).slice(looks.get(session) ?? 0);
  looks.set(session, (looks.get(session) ?? 0) + news.length);
  return news;
};

const shipped = async from =>
  (await readFile(new URL(from, assets), 'utf8')).replace('__NEOSIAN__', JSON.stringify(binary));
const plugin = join(root, 'plugin');
await cp(new URL('remote/attached.js', assets), join(plugin, 'attached.js'));
await writeFile(join(plugin, 'package.json'), '{"type":"module"}');
await writeFile(join(plugin, 'tui.js'), await shipped('opencode-remote/tui.js'));
await writeFile(join(plugin, 'pi.js'), stripTypeScriptTypes(await shipped('pi-remote.ts')));
const drawn = join(plugin, 'node_modules/@opentui/core');
await mkdir(drawn, { recursive: true });
await writeFile(join(drawn, 'package.json'), '{"type":"module","exports":"./index.js"}');
await writeFile(join(drawn, 'index.js'), 'export class TextRenderable { constructor(_renderer, options) { Object.assign(this, options); } }');
const load = async name => (await import(pathToFileURL(join(plugin, name)).href)).default;

test('OpenCode finds the window part beside an empty server part', async () => {
  const described = JSON.parse(await readFile(new URL('opencode-remote/package.json', assets), 'utf8'));
  assert.deepEqual(described.exports, { '.': './server.js', './tui': './tui.js' });
  const server = (await import(new URL('opencode-remote/server.js', assets).href)).default;
  assert.equal(server.id, 'neosian-remote');
  assert.equal(await server.setup(), undefined);
});

async function opencode({ tabs = [], shown, asked = [], messages = async () => ({ data: [] }) }) {
  const state = { shown, tabs, did: [], line: null, fails: null, status: 'idle' };
  let hear, place = 0;
  const did = (what, answer) => async input => {
    if (state.fails === what) throw new Error('not now');
    state.did.push([what, input]);
    return answer?.(input);
  };
  const stop = (await load('tui.js')).setup({
    options: {}, location: { directory: root }, renderer: {},
    keymap: { commands: () => [{ slash: { name: 'models' } }, { slash: { name: 'new', aliases: ['clear'] } }, {}] },
    client: {
      session: {
        prompt: did('prompt', () => ({ id: `in-${place += 1}` })), interrupt: did('interrupt'),
        command: did('command'), compact: did('compact'),
        form: { list: async () => ({ data: [] }), reply: did('form'), cancel: did('cancel') },
      },
      permission: { list: async () => ({ data: asked }), reply: did('permission') },
      command: { list: async () => ({ data: [{ name: 'greet' }] }) },
      message: { list: messages },
    },
    data: {
      listen: handler => { hear = handler; return () => { hear = undefined; }; },
      location: { default: () => ({ directory: root }) },
      session: {
        get: () => undefined,
        root: id => (id.startsWith('child-of-') ? id.slice(9) : undefined),
        status: () => state.status,
      },
    },
    ui: {
      router: { current: () => (state.shown ? { type: 'session', sessionID: state.shown } : { type: 'home' }) },
      tabs: { enabled: () => state.tabs.length > 0, list: () => state.tabs.map(sessionID => ({ sessionID })) },
      slot: ({ render }) => { state.line = render(); },
    },
  });
  open.push(stop);
  const event = (type, sessionID, data = {}) => hear?.({ details: { type: /^(permission|form)\./.test(type) ? type : `session.${type}`, data: { sessionID, ...data } } });
  const reads = (session, inboxID, text, more = {}) => {
    event('inbox.enqueued', session, { inboxID, item: { type: 'user', delivery: 'queue', payload: { text }, ...more } });
    event('inbox.delivered', session, { inboxID });
  };
  return { state, stop, event, reads };
}

test('an open OpenCode session is directed, and one that is left is not', async () => {
  const { state, stop, event, reads } = await opencode({ shown: 'child-of-oc-1', tabs: ['oc-1', 'oc-2'] });
  const [begun] = await told('oc-1', 'argv');
  assert.deepEqual(begun.argv, ['remote', 'attach', '--agent', 'opencode', '--session', 'oc-1', '--folder', root]);
  await told('oc-2', 'argv');
  say('oc-1', { event: 'ready', status: 'remote control is on' });
  await until(() => state.line.content === 'neosian: remote control is on' && state.line.visible, 'the line');
  say('oc-1', { do: 'prompt', id: 'a', text: 'Fix it' });
  await until(() => state.did.length, 'the prompt');
  assert.deepEqual(state.did.pop(), ['prompt', { sessionID: 'oc-1', text: 'Fix it', delivery: 'queue' }]);
  event('execution.started', 'oc-1');
  reads('oc-1', 'in-1', 'Fix it');
  event('step.started', 'oc-1', { model: { id: 'm-1' } });
  event('text.delta', 'oc-1', { assistantMessageID: 'x', ordinal: 0, delta: 'Do' });
  event('text.delta', 'oc-1', { assistantMessageID: 'x', ordinal: 0, delta: 'ne' });
  event('tool.input.started', 'oc-1', { id: 't', name: 'shell' });
  event('tool.called', 'oc-1', { id: 't', input: { command: 'ls' } });
  event('tool.success', 'oc-1', { id: 't', content: [{ text: 'a.js' }, { type: 'file', uri: 'data:image/png;base64,AAAA' }, { type: 'file', uri: 'file:///b.png' }] });
  event('step.started', 'child-of-oc-1', { model: { id: 'small' } });
  event('execution.succeeded', 'oc-1');
  assert.deepEqual(await told('oc-1', 'end'), [
    { kind: 'said', id: 'a', text: 'Fix it', from: 'remote', later: false },
    { kind: 'start', begun: null },
    { kind: 'start', begun: 'a' },
    { kind: 'model', model: 'm-1' },
    { kind: 'text', step: 'x:0', add: 'Done' },
    { kind: 'tool', id: 't', tool: 'shell', detail: 'ls' },
    { kind: 'picture', of: 't', data: 'AAAA' },
    { kind: 'done', id: 't', ok: true, output: 'a.js\n\n' },
    { kind: 'end', stopped: false },
  ]);
  reads('oc-1', 'other-1', 'Typed here');
  reads('oc-1', 'other-2', 'A message', { type: 'synthetic' });
  const said = (await nothing('oc-1')).map(one => [one.text, one.from]);
  assert.deepEqual(said, [['Typed here', 'terminal'], ['A message', 'other']]);
  // Nothing of one session reaches another.
  assert.deepEqual(await nothing('oc-2'), []);
  Object.assign(state, { tabs: ['oc-1'], shown: 'oc-1' });
  await told('oc-2', 'ended');
  stop();
  await told('oc-1', 'ended');
  assert.equal(state.line.visible, false);
});

test('one that is to go in now comes into the turn that runs, in OpenCode and in Pi', async () => {
  const { state, event, reads } = await opencode({ shown: 'oc-now', tabs: ['oc-now'] });
  await told('oc-now', 'argv');
  event('execution.started', 'oc-now');
  say('oc-now', { do: 'prompt', id: 'a', text: 'Skip the docs', now: true });
  await until(() => state.did.length, 'the prompt');
  assert.deepEqual(state.did.pop(), ['prompt', { sessionID: 'oc-now', text: 'Skip the docs', delivery: 'steer' }]);
  reads('oc-now', 'in-1', 'Skip the docs', { delivery: 'steer' });
  event('execution.succeeded', 'oc-now');
  const found = (await told('oc-now', 'end')).map(one => [one.kind, one.begun ?? one.id]);
  assert.deepEqual(found, [['start', undefined], ['said', 'a'], ['start', 'a'], ['end', undefined]]);

  const other = await pi('pi-now');
  await told('pi-now', 'model');
  other.event('agent_start');
  say('pi-now', { do: 'prompt', id: 'a', text: 'Skip the docs', now: true });
  say('pi-now', { do: 'prompt', id: 'b', text: 'Then that' });
  await until(() => other.state.did.length === 2, 'the prompts');
  assert.deepEqual(other.state.did.map(([, text, how]) => [text, how.deliverAs]), [['Skip the docs', 'steer'], ['Then that', 'followUp']]);
  other.event('session_shutdown');
});

test('OpenCode’s own commands run there, and the rest is refused by its reason', async () => {
  const { state, stop, event, reads } = await opencode({ shown: 'oc-3' });
  await told('oc-3', 'argv');
  say('oc-3', { do: 'prompt', id: 'a', text: '/greet dear Ada' });
  await until(() => state.did.length, 'the command');
  assert.deepEqual(state.did.pop(), ['command', { sessionID: 'oc-3', name: 'greet', text: 'dear Ada' }]);
  reads('oc-3', 'c-1', 'Say hello to dear Ada', { delivery: 'steer' });
  const [said, start] = await told('oc-3', 'start');
  assert.deepEqual([said.text, start], ['/greet dear Ada', { kind: 'start', begun: 'a' }]);
  say('oc-3', { do: 'prompt', id: 'b', text: '/compact' });
  assert.deepEqual((await told('oc-3', 'end')).map(one => one.kind), ['said', 'start', 'end']);
  assert.deepEqual(state.did.pop(), ['compact', { sessionID: 'oc-3' }]);
  for (const [text, why] of [['/models', 'terminal'], ['/clear', 'terminal'], ['/nothing at all', 'unknown']]) {
    say('oc-3', { do: 'prompt', id: text, text });
    assert.equal((await told('oc-3', 'refused')).at(-1).why, why);
  }
  state.fails = 'prompt';
  say('oc-3', { do: 'prompt', id: 'c', text: 'Go on' });
  assert.equal((await told('oc-3', 'refused')).at(-1).why, 'not now');
  state.fails = null;
  // A path is no command. What waits, and is taken back at the terminal, is not read.
  event('execution.started', 'oc-3');
  say('oc-3', { do: 'prompt', id: 'd', text: '/tmp/x is a file' });
  await until(() => state.did.length, 'the prompt');
  assert.equal(state.did.pop()[1].text, '/tmp/x is a file');
  event('inbox.cancelled', 'oc-3', { inboxID: 'in-1' });
  const last = await told('oc-3', 'refused');
  assert.deepEqual([last.find(one => one.id === 'd').later, last.at(-1).why], [true, 'dropped']);
  say('oc-3', { do: 'stop' });
  await until(() => state.did.length, 'the stop');
  assert.deepEqual(state.did.pop(), ['interrupt', { sessionID: 'oc-3' }]);
  event('execution.interrupted', 'oc-3');
  assert.equal((await told('oc-3', 'end')).at(-1).stopped, true);
  say('oc-3', { do: 'stop' });
  await nothing('oc-3');
  assert.deepEqual(state.did, []);
  stop();
});

test('a permission in OpenCode has one answer, with all that decides', async () => {
  const waiting = { id: 'p-0', sessionID: 'oc-4', action: 'webfetch', resources: ['https://a.example'] };
  const { state, stop, event } = await opencode({ shown: 'oc-4', asked: [waiting] });
  const first = (await told('oc-4', 'ask')).at(-1);
  assert.deepEqual([first.id, first.tool, first.detail], ['p-0', 'webfetch', 'https://a.example']);
  event('execution.started', 'oc-4');
  const ask = async (id, name, input, more = {}, session = 'oc-4') => {
    event('tool.input.started', session, { id: `call-${id}`, name });
    event('tool.called', session, { id: `call-${id}`, input });
    event('permission.asked', session, { id, action: name, resources: [], source: { id: `call-${id}` }, ...more });
    const { kind, ...told_ } = (await told('oc-4', 'ask')).at(-1);
    return told_;
  };
  const empty = { before: null, change: null, more: '', why: '', plan: false, questions: null };
  assert.deepEqual(await ask('p-1', 'shell', { command: 'rm x', description: 'Clean', timeout: 5, background: false }, { resources: ['rm x'] }),
    { ...empty, id: 'p-1', tool: 'shell', detail: 'rm x', why: 'Clean', more: 'timeout: 5' });
  say('oc-4', { do: 'answer', id: 'p-1', allow: true, message: 'no' });
  assert.deepEqual((await told('oc-4', 'answered')).at(-1), { kind: 'answered', id: 'p-1', by: 'remote', allow: true, answers: null });
  assert.deepEqual(state.did.pop(), ['permission', { sessionID: 'oc-4', requestID: 'p-1', decision: 'once' }]);
  // OpenCode reports every answer again. That is no second one.
  event('permission.replied', 'oc-4', { requestID: 'p-1' });
  assert.deepEqual(await nothing('oc-4'), []);
  // A file by its name in the project, with what goes and what comes.
  assert.deepEqual(await ask('p-2', 'edit', { filePath: join(root, 'a.js'), oldString: 'x', newString: '', replaceAll: true }, { resources: ['/etc/hosts'] }),
    { ...empty, id: 'p-2', tool: 'edit', detail: 'a.js', before: 'x', change: '', more: 'replaceAll: true, edit: /etc/hosts' });
  say('oc-4', { do: 'answer', id: 'p-2', allow: false, message: 'They said no.' });
  await told('oc-4', 'answered');
  assert.deepEqual(state.did.pop()[1], { sessionID: 'oc-4', requestID: 'p-2', decision: 'reject', message: 'They said no.' });
  // A subagent's question is the person's too. The terminal was first.
  assert.equal((await ask('p-3', 'shell', { command: 'ls' }, {}, 'child-of-oc-4')).id, 'p-3');
  event('permission.replied', 'child-of-oc-4', { requestID: 'p-3' });
  assert.equal((await told('oc-4', 'answered')).at(-1).by, 'elsewhere');
  say('oc-4', { do: 'answer', id: 'p-3', allow: true });
  await nothing('oc-4');
  assert.deepEqual(state.did, []);
  // Both in the same moment: OpenCode took the other one.
  await ask('p-4', 'shell', { command: 'ls' });
  state.fails = 'permission';
  say('oc-4', { do: 'answer', id: 'p-4', allow: true });
  assert.equal((await told('oc-4', 'answered')).at(-1).by, 'elsewhere');
  stop();
});

test('OpenCode’s questions are answered with the values it knows', async () => {
  const { state, stop, event } = await opencode({ shown: 'oc-5' });
  await told('oc-5', 'argv');
  const fields = [
    { key: 'drink', description: 'Tea or coffee?', type: 'string', options: [{ value: 't', label: 'Tea', description: 'Green' }, { value: 'c', label: 'Coffee' }] },
    { key: 'with', title: 'With what?', type: 'multiselect', options: [{ value: 'm', label: 'Milk' }, { value: 's', label: 'Sugar' }] },
    { key: 'cups', type: 'integer' }, { key: 'secret', hidden: true },
  ];
  event('form.created', undefined, { form: { id: 'f-1', sessionID: 'oc-5', title: 'Drinks', fields } });
  const ask = (await told('oc-5', 'ask')).at(-1);
  assert.deepEqual(ask.questions.map(one => [one.question, one.options.map(({ label }) => label), one.multiSelect]),
    [['Tea or coffee?', ['Tea', 'Coffee'], false], ['With what?', ['Milk', 'Sugar'], true], ['Drinks', [], false]]);
  say('oc-5', { do: 'answer', id: 'f-1', allow: true, answers: { 'Tea or coffee?': 'Tea', 'With what?': 'Milk, honey', Drinks: '2' } });
  assert.deepEqual((await told('oc-5', 'answered')).at(-1).answers, ['Tea', 'Milk, honey', '2']);
  assert.deepEqual(state.did.pop(), ['form', { sessionID: 'oc-5', formID: 'f-1', answer: { drink: 't', with: ['m', 'honey'], cups: 2 } }]);
  event('form.created', undefined, { form: { id: 'f-2', sessionID: 'oc-5', title: 'Again?', fields: fields.slice(0, 1) } });
  await told('oc-5', 'ask');
  say('oc-5', { do: 'answer', id: 'f-2', allow: false });
  await told('oc-5', 'answered');
  assert.deepEqual(state.did.pop(), ['cancel', { sessionID: 'oc-5', formID: 'f-2' }]);
  stop();
});

test('a process that ends by accident is started again, and hears what is open', async () => {
  const { state, stop, event } = await opencode({ shown: 'oc-6' });
  await told('oc-6', 'argv');
  say('oc-6', { event: 'ready', status: 'on' });
  await until(() => state.line.visible, 'the line');
  event('execution.started', 'oc-6');
  event('permission.asked', 'oc-6', { id: 'p-1', action: 'shell', resources: ['ls'] });
  await told('oc-6', 'ask');
  say('oc-6', 'dies');
  await until(() => !state.line.visible, 'the line is gone');
  assert.deepEqual((await told('oc-6', 'ask')).map(one => one.kind ?? 'argv'), ['argv', 'start', 'ask']);
  // Only the person can change this, so it is not tried again.
  say('oc-6', { event: 'stopped', reason: 'off on this computer' });
  say('oc-6', 'dies');
  await pause(2300);
  assert.deepEqual(await nothing('oc-6'), []);
  stop();
});

async function pi(session, { mode = 'tui', branch = [] } = {}) {
  const handlers = {};
  const state = { did: [], status: undefined, idle: true, pending: false };
  const at = {
    mode, cwd: root, model: { id: 'm-1' }, sessionManager: { getSessionId: () => session, getBranch: () => branch },
    isIdle: () => state.idle, hasPendingMessages: () => state.pending,
    abort: () => state.did.push(['abort']), compact: options => state.did.push(['compact', options]),
    ui: { setStatus: (_key, text) => { state.status = text; } },
  };
  (await load('pi.js'))({
    on: (event, handler) => { handlers[event] = handler; },
    sendUserMessage: (text, how) => state.did.push(['prompt', text, how]),
    getCommands: () => [{ name: 'greet', source: 'prompt' }, { name: 'wave', source: 'extension' }],
  });
  const event = (type, about = {}) => handlers[type]({ type, ...about }, at);
  event('session_start');
  open.push(() => event('session_shutdown'));
  const message = (role, content, more = {}) => event('message_start', { message: { role, content, ...more } });
  return { state, event, message, at };
}

const PAST = '2026-12-31T09:00:00.000Z';
const BEFORE = { kind: 'before', all: [
  { at: PAST, from: 'terminal', text: 'Fix it' },
  { at: PAST, from: 'agent', text: 'I look.' },
  { at: PAST, tool: 'shell', detail: 'make', output: 'no rule', ok: false },
] };

test('what was said in OpenCode before comes before what happens now', async () => {
  let give;
  const asked = [];
  const { event } = await opencode({ shown: 'oc-9', messages: input => { asked.push(input); return new Promise(resolve => { give = resolve; }); } });
  await told('oc-9', 'argv');
  event('execution.started', 'oc-9');
  assert.deepEqual(await nothing('oc-9'), []);
  assert.deepEqual(asked, [{ sessionID: 'oc-9', limit: 200, order: 'desc' }]);
  const time = { created: Date.parse(PAST) };
  give({ data: [
    { type: 'idle', time },
    { type: 'assistant', time, content: [{ type: 'reasoning', text: 'Hm' }, { type: 'text', text: 'I look.' },
      { type: 'tool', id: 't', name: 'shell', state: { status: 'error', input: { command: 'make' }, error: { message: 'no rule' } } }] },
    { type: 'user', time, text: 'Fix it' },
  ] });
  assert.deepEqual(await told('oc-9', 'start'), [BEFORE, { kind: 'start', begun: null }]);
  // One that cannot say is directed all the same.
  const other = await opencode({ shown: 'oc-10', messages: async () => { throw new Error('unknown'); } });
  await told('oc-10', 'argv');
  other.event('execution.started', 'oc-10');
  assert.deepEqual(await told('oc-10', 'start'), [{ kind: 'start', begun: null }]);
});

test('what was said in Pi before comes first', async () => {
  const entry = message => ({ type: 'message', timestamp: PAST, message });
  await pi('pi-9', { branch: [
    { type: 'model_change', timestamp: PAST },
    entry({ role: 'user', content: 'Fix it' }),
    entry({ role: 'assistant', content: [{ type: 'thinking', thinking: 'Hm' }, { type: 'text', text: 'I look.' },
      { type: 'toolCall', id: 't', name: 'shell', arguments: { command: 'make' } }] }),
    entry({ role: 'toolResult', toolCallId: 't', isError: true, content: [{ type: 'text', text: 'no rule' }] }),
  ] });
  const [, before, model] = await told('pi-9', 'model');
  assert.deepEqual([before, model.kind], [BEFORE, 'model']);
});

test('an open Pi session is directed until Pi leaves it', async () => {
  const { state, event, message } = await pi('pi-1');
  const [begun] = await told('pi-1', 'model');
  assert.deepEqual(begun.argv, ['remote', 'attach', '--agent', 'pi', '--session', 'pi-1', '--folder', root]);
  say('pi-1', { event: 'ready', status: 'remote control is on' });
  await until(() => state.status === 'neosian: remote control is on', 'the status');
  say('pi-1', { do: 'prompt', id: 'a', text: 'Fix it' });
  await until(() => state.did.length, 'the prompt');
  assert.deepEqual(state.did.pop(), ['prompt', 'Fix it', {}]);
  event('agent_start');
  message('user', [{ type: 'text', text: 'Fix it' }]);
  message('assistant', []);
  for (const delta of ['Do', 'ne']) event('message_update', { assistantMessageEvent: { type: 'text_delta', contentIndex: 0, delta } });
  event('tool_execution_start', { toolCallId: 't', toolName: 'read', args: { path: join(root, 'a.js') } });
  event('tool_execution_end', { toolCallId: 't', isError: true, result: { content: [{ text: 'gone' }, { type: 'image', data: 'BBBB', mimeType: 'image/png' }] } });
  event('agent_settled');
  assert.deepEqual((await told('pi-1', 'end')).slice(0), [
    { kind: 'said', id: 'a', text: 'Fix it', from: 'remote', later: false },
    { kind: 'start', begun: null },
    { kind: 'start', begun: 'a' },
    { kind: 'text', step: '2:0', add: 'Done' },
    { kind: 'tool', id: 't', tool: 'read', detail: 'a.js' },
    { kind: 'picture', of: 't', data: 'BBBB' },
    { kind: 'done', id: 't', ok: false, output: 'gone' },
    { kind: 'end', stopped: false },
  ]);
  event('input', { source: 'interactive', text: 'Typed' });
  message('user', 'Typed');
  message('custom', 'A message');
  message('custom', 'Not shown', { display: false });
  assert.deepEqual((await nothing('pi-1')).map(one => [one.text, one.from]), [['Typed', 'terminal'], ['A message', 'other']]);
  event('session_shutdown');
  await told('pi-1', 'ended');
  assert.equal(state.status, undefined);
});

test('Pi’s commands run as at its terminal, and a stop gives back what waited', async () => {
  const { state, event, message } = await pi('pi-2');
  await told('pi-2', 'model');
  const send = async (id, text) => { say('pi-2', { do: 'prompt', id, text }); return until(() => log('pi-2').find(one => one.id === id), id); };
  await send('a', '/greet dear Ada');
  await until(() => state.did.length, 'the template');
  assert.deepEqual(state.did.pop(), ['prompt', '/greet dear Ada', { expandPromptTemplates: true }]);
  message('user', 'Say hello to dear Ada');
  assert.equal((await told('pi-2', 'start')).at(-1).begun, 'a');
  await send('b', '/wave');
  assert.deepEqual((await told('pi-2', 'end')).map(one => one.kind), ['said', 'start', 'end']);
  state.did.length = 0;
  await send('c', '/compact keep the plan');
  await told('pi-2', 'end');
  assert.deepEqual(state.did.pop(), ['compact', { customInstructions: 'keep the plan' }]);
  for (const [text, why] of [['/model', 'terminal'], ['/nothing', 'unknown']]) {
    await send(text, text);
    assert.equal((await told('pi-2', 'refused')).at(-1).why, why);
  }
  event('agent_start');
  await send('d', 'One');
  await send('e', '/tmp/x is a file');
  await until(() => state.did.length === 2, 'both');
  assert.deepEqual(state.did.splice(0).map(([, text, how]) => [text, how.deliverAs]), [['One', 'followUp'], ['/tmp/x is a file', 'followUp']]);
  say('pi-2', { do: 'stop' });
  await until(() => state.did.length, 'the stop');
  assert.deepEqual(state.did.pop(), ['abort']);
  event('message_end', { message: { role: 'assistant', stopReason: 'aborted' } });
  event('agent_settled');
  const last = await told('pi-2', 'end');
  assert.deepEqual(last.filter(one => one.kind === 'refused').map(one => [one.id, one.why]), [['d', 'back'], ['e', 'back']]);
  assert.equal(last.at(-1).stopped, true);
  event('session_shutdown');
});

test('Pi without a window is not attached', async () => {
  await pi('pi-3', { mode: 'print' });
  await pause(100);
  assert.deepEqual(log('pi-3'), []);
});
