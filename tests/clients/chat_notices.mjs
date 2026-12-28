// Execute the shipped chat notices of OpenCode and Pi against doubles of their
// hosts and a listener that says what the test tells it, without either client,
// a neosian binary or a network: node --test tests/clients/chat_notices.mjs
import assert from 'node:assert/strict';
import { chmod, cp, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { stripTypeScriptTypes } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { pathToFileURL } from 'node:url';

const assets = new URL('../../assets/clients/', import.meta.url);
const root = await mkdtemp(join(tmpdir(), 'neosian-chat-notices-'));
after(() => rm(root, { recursive: true, force: true }));
const ROOM = '0b0f4e7e-0000-4000-8000-000000000001';
const OTHER = '0b0f4e7e-0000-4000-8000-000000000002';

// The double prints each line put into its session's file, and keeps what it
// was started with and what it was told.
const binary = join(root, 'neosian');
await writeFile(binary, `#!${process.execPath}
const fs = require('node:fs');
const session = process.argv[process.argv.indexOf('--session') + 1];
const at = name => ${JSON.stringify(root)} + '/' + session + '.' + name;
const keep = value => fs.appendFileSync(at('log'), JSON.stringify(value) + '\\n');
keep({ argv: process.argv.slice(2), cwd: process.cwd() });
process.stdin.setEncoding('utf8');
process.stdin.on('data', text => keep({ used: text }));
process.stdin.on('end', () => { keep({ ended: true }); process.exit(0); });
let seen = 0;
setInterval(() => {
  const text = fs.existsSync(at('say')) ? fs.readFileSync(at('say'), 'utf8') : '';
  if (text.length > seen) { process.stdout.write(text.slice(seen)); seen = text.length; }
}, 5);
`);
await chmod(binary, 0o755);

const say = (session, value) => writeFile(join(root, session + '.say'), JSON.stringify(value) + '\n', { flag: 'a' });
const log = async session => {
  try {
    return (await readFile(join(root, session + '.log'), 'utf8')).trim().split('\n').map(JSON.parse);
  } catch { return []; }
};
const until = async (check, what) => {
  for (let turn = 0; turn < 600; turn += 1) {
    if (await check()) return;
    await new Promise(resolve => setTimeout(resolve, 5));
  }
  assert.fail(`never: ${what}`);
};
const quiet = () => new Promise(resolve => setTimeout(resolve, 60));
const message = (chat, name, wake = true) => ({ event: 'message', chat, seq: 2, wake, name,
  notice: `[neosian chat] An agent of ${name} wrote to you in chat ${chat}.` });
// What the listener was told of its session, a word or an empty line each.
const does = async session => (await log(session)).map(one => one.used ?? '').join('').split('\n').slice(0, -1);
const started = async session => (await log(session)).filter(one => one.argv).length;
const ended = async session => (await log(session)).some(one => one.ended);

const shipped = async from =>
  (await readFile(new URL(from, assets), 'utf8')).replace('__NEOSIAN__', JSON.stringify(binary));
const plugin = join(root, 'plugin');
await cp(new URL('chat/listener.js', assets), join(plugin, 'listener.js'));
await writeFile(join(plugin, 'package.json'), '{"type":"module"}');
await writeFile(join(plugin, 'tui.js'), await shipped('opencode-chat/tui.js'));
await writeFile(join(plugin, 'pi.js'), stripTypeScriptTypes(await shipped('pi-chat.ts')));
const load = async name => (await import(pathToFileURL(join(plugin, name)).href)).default;

test('OpenCode finds the window part beside an empty server part', async () => {
  const described = JSON.parse(await readFile(new URL('opencode-chat/package.json', assets), 'utf8'));
  assert.deepEqual(described.exports, { '.': './server.js', './tui': './tui.js' });
  const server = (await import(new URL('opencode-chat/server.js', assets).href)).default;
  assert.equal(server.id, 'neosian-chat');
  assert.equal(await server.setup(), undefined);
});

async function opencode({ tabs = [], route }) {
  const state = { route, tabs, status: new Map(), sent: [], toasts: [], refuse: false };
  let hear;
  const stop = (await load('tui.js')).setup({
    options: {}, location: { directory: root },
    client: { session: { synthetic: async input => {
      if (state.refuse) throw new Error('not now');
      state.sent.push(input);
    } } },
    data: {
      listen: handler => { hear = handler; return () => { hear = undefined; }; },
      location: { default: () => ({ directory: root }) },
      session: {
        get: () => undefined,
        root: id => (id.startsWith('child-of-') ? id.slice(9) : undefined),
        status: id => state.status.get(id) ?? 'idle',
      },
    },
    ui: {
      router: { current: () => state.route },
      tabs: { enabled: () => state.tabs.length > 0, list: () => state.tabs.map(sessionID => ({ sessionID })) },
      toast: { show: ({ message: text }) => state.toasts.push(text) },
    },
  });
  return { state, stop, event: (type, sessionID, data = {}) =>
    hear?.({ details: { type, data: { sessionID, ...data } } }) };
}

test('an open OpenCode session starts a turn, once for each chat', async () => {
  const { state, stop, event } = await opencode({ route: { type: 'session', sessionID: 'child-of-oc-1' } });
  await until(() => started('oc-1'), 'the listener starts');
  assert.deepEqual((await log('oc-1'))[0].argv,
    ['chat', 'wait', '--attached', '--agent', 'opencode', '--session', 'oc-1']);
  await say('oc-1', { event: 'ready', session: 'w-1' });
  await say('oc-1', message(ROOM, 'Bo'));
  await until(() => state.sent.length === 1, 'an idle session is told');
  assert.deepEqual(state.sent[0], { sessionID: 'oc-1', text: message(ROOM, 'Bo').notice,
    description: 'neosian message', delivery: 'queue' });
  // Busy: one notice for each chat when the turn is over, kept when refused.
  state.status.set('oc-1', 'running');
  event('session.execution.started', 'oc-1');
  await until(async () => (await does('oc-1')).length === 3, 'use is reported');
  assert.deepEqual(await does('oc-1'), ['idle', '', 'working']);
  await say('oc-1', message(ROOM, 'Bo'));
  await say('oc-1', message(ROOM, 'Bo again'));
  await say('oc-1', message(OTHER, 'Cy'));
  await quiet();
  assert.equal(state.sent.length, 1);
  state.status.set('oc-1', 'idle');
  state.refuse = true;
  event('session.execution.succeeded', 'oc-1');
  await until(async () => (await does('oc-1')).at(-1) === 'idle', 'the end of a turn is reported');
  await quiet();
  state.refuse = false;
  event('session.execution.succeeded', 'oc-1');
  await until(() => state.sent.length === 2, 'the end of a turn tells');
  assert.equal(state.sent[1].text, [message(ROOM, 'Bo again').notice, message(OTHER, 'Cy').notice].join('\n\n'));
  // One that may not start a turn is a line for the person.
  await say('oc-1', message(ROOM, 'Bo', false));
  await until(() => state.toasts.length === 1, 'a line on the screen');
  assert.deepEqual([state.toasts[0], state.sent.length], ['New neosian message from Bo', 2]);
  stop();
  await until(() => ended('oc-1'), 'the listener ends with the window');
});

test('an OpenCode agent that read the chat is not told of it again', async () => {
  const { state, stop, event } = await opencode({ route: { type: 'session', sessionID: 'oc-2' } });
  await until(() => started('oc-2'), 'the listener starts');
  state.status.set('oc-2', 'running');
  const read = (id, input, how = 'success') => {
    event('session.tool.called', 'oc-2', { id, input });
    event(`session.tool.${how}`, 'oc-2', { id });
  };
  await say('oc-2', message(ROOM, 'Bo'));
  await say('oc-2', message(OTHER, 'Cy'));
  await quiet();
  read('call-1', { command: 'read', chat: ROOM });
  read('call-2', { command: 'read', chat: OTHER }, 'failed');
  read('call-3', { command: 'read', chat: OTHER, before: 5 });
  // A message that came while the chat was being read is news.
  event('session.tool.called', 'oc-2', { id: 'call-4', input: { command: 'read', chat: OTHER } });
  await say('oc-2', message(OTHER, 'Cy later'));
  await quiet();
  event('session.tool.success', 'oc-2', { id: 'call-4' });
  state.status.set('oc-2', 'idle');
  event('session.execution.succeeded', 'oc-2');
  await until(() => state.sent.length === 1, 'the end of a turn tells');
  assert.equal(state.sent[0].text, message(OTHER, 'Cy later').notice);
  stop();
});

test('a chat read within OpenCode\'s execute tool counts as read', async () => {
  const { state, stop, event } = await opencode({ route: { type: 'session', sessionID: 'oc-5' } });
  await until(() => started('oc-5'), 'the listener starts');
  state.status.set('oc-5', 'running');
  await say('oc-5', message(ROOM, 'Bo'));
  await say('oc-5', message(OTHER, 'Cy'));
  await quiet();
  const calls = (...statuses) => ({ id: 'call-1', metadata: { toolCalls: statuses.map((status, at) => (
    { tool: 'neosian.chat', status, input: { command: 'read', chat: [ROOM, OTHER][at] } })) } });
  event('session.tool.called', 'oc-5', { id: 'call-1', input: { code: 'return await tools.neosian.chat({})' } });
  event('session.tool.progress', 'oc-5', calls('running'));
  event('session.tool.progress', 'oc-5', calls('completed', 'running'));
  event('session.tool.success', 'oc-5', calls('completed', 'error'));
  state.status.set('oc-5', 'idle');
  event('session.execution.succeeded', 'oc-5');
  await until(() => state.sent.length === 1, 'the end of a turn tells');
  assert.equal(state.sent[0].text, message(OTHER, 'Cy').notice);
  stop();
});

test('every OpenCode tab listens until it is closed', async () => {
  const { state, stop, event } = await opencode({ route: { type: 'home' }, tabs: ['oc-3', 'oc-4'] });
  await until(async () => await started('oc-3') && await started('oc-4'), 'both listen');
  state.tabs = ['oc-4'];
  await until(() => ended('oc-3'), 'a closed tab ends its listener');
  event('session.deleted', 'oc-4');
  await until(() => ended('oc-4'), 'a deleted session ends its listener');
  stop();
});

async function pi({ mode = 'tui', session }) {
  const state = { idle: true, sent: [], notes: [], refuse: false };
  const handlers = new Map();
  const ctx = { mode, cwd: root, isIdle: () => state.idle,
    sessionManager: { getSessionId: () => session },
    ui: { notify: text => state.notes.push(text) } };
  (await load('pi.js'))({
    on: (event, handler) => handlers.set(event, handler),
    sendMessage: (value, options) => state.sent.push({ ...value, ...options }),
  });
  return { state, emit: (event, data = {}) => handlers.get(event)?.(data, ctx) };
}

test('an open Pi session starts a turn and names itself in the chat tool', async () => {
  const { state, emit } = await pi({ session: 'pi-1' });
  emit('session_start', { reason: 'startup' });
  await until(() => started('pi-1'), 'the listener starts');
  assert.deepEqual((await log('pi-1'))[0].argv.slice(3), ['--agent', 'pi', '--session', 'pi-1']);
  await say('pi-1', { event: 'ready', session: 'w-pi' });
  await say('pi-1', message(ROOM, 'Bo'));
  await until(() => state.sent.length === 1, 'an idle session is told');
  assert.deepEqual(state.sent[0], { customType: 'neosian-chat', content: message(ROOM, 'Bo').notice,
    display: true, triggerTurn: true, deliverAs: 'followUp' });
  state.idle = false;
  emit('agent_start');
  await say('pi-1', message(ROOM, 'Bo'));
  await say('pi-1', message(OTHER, 'Cy'));
  await quiet();
  const call = (toolCallId, input, isError = false, toolName = 'mcp__neosian__chat') => {
    emit('tool_call', { toolName, toolCallId, input });
    emit('tool_result', { toolName, toolCallId, isError });
    return input;
  };
  assert.equal(call('c1', { command: 'read', chat: ROOM, session: 'w-other' }).session, 'w-pi');
  call('c2', { command: 'read', chat: OTHER }, true);
  assert.deepEqual(call('c3', { command: 'read', chat: OTHER }, false, 'bash'), { command: 'read', chat: OTHER });
  state.idle = true;
  emit('agent_settled');
  await until(() => state.sent.length === 2, 'the end of a turn tells');
  assert.equal(state.sent[1].content, message(OTHER, 'Cy').notice);
  await say('pi-1', message(ROOM, 'Bo', false));
  await until(() => state.notes.length === 1, 'a line on the screen');
  emit('session_shutdown', { reason: 'quit' });
  await until(() => ended('pi-1'), 'the listener ends with the session');
});

test('Pi without a window does not listen', async () => {
  const { emit } = await pi({ mode: 'print', session: 'pi-2' });
  emit('session_start', { reason: 'startup' });
  await quiet();
  assert.equal(await started('pi-2'), 0);
  assert.deepEqual(emit('tool_call', { toolName: 'mcp__neosian__chat', toolCallId: 'c', input: {} }), undefined);
});

test('a listener that a person must help is not started again', async () => {
  const { state, emit } = await pi({ session: 'pi-3' });
  emit('session_start', { reason: 'startup' });
  await until(() => started('pi-3'), 'the listener starts');
  await say('pi-3', { event: 'stopped', reason: 'Sign in again.' });
  await say('pi-3', { event: 'something a later neosian says' });
  await writeFile(join(root, 'pi-3.say'), 'not JSON\n', { flag: 'a' });
  await quiet();
  assert.deepEqual([state.sent, state.notes, await started('pi-3')], [[], [], 1]);
  emit('session_shutdown', { reason: 'quit' });
});
