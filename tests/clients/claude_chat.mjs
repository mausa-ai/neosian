// Execute the shipped chat notices with a deterministic public-host double,
// without a Claude installation, a neosian binary or a network.
import assert from 'node:assert/strict';
import { test } from 'node:test';

const moduleUrl = new URL('../../assets/clients/claude-chat/hooks/register.js', import.meta.url);
const ROOM = '0b0f4e7e-0000-4000-8000-000000000001';
const OTHER = '0b0f4e7e-0000-4000-8000-000000000002';
let serial = 0;

const settle = async () => { for (let turn = 0; turn < 40; turn += 1) await Promise.resolve(); };
const line = value => JSON.stringify(value) + '\n';
const told = (chat, name, wake = true) => line({ event: 'message', chat, seq: 2, wake, name,
  notice: `[neosian chat] An agent of ${name} wrote to you in chat ${chat}.` });

async function harness(extra = {}) {
  const handlers = [];
  const children = [];
  const prompts = [];
  const toasts = [];
  const timers = [];
  const $ = {
    plugin: { root: '/plugin' },
    clock: { after: (ms, fn) => { timers.push({ ms, fn }); return { cancel: () => {} }; } },
    session: { id: async () => 'native-1' },
    mcp: { connect: async server => {
      assert.equal(server, 'neosian');
      return extra.connect?.() ?? { isConnected: true, server };
    } },
    fs: { read: async path => {
      assert.equal(path, '/plugin/bridge.json');
      return extra.bridge ?? '{"neosian":"/bin/neosian"}';
    } },
    tool: { list: async () => {
      if (extra.noList) throw new Error('not on this Claude Code');
      return (extra.tools?.() ?? ['Read', 'mcp__neosian__chat']).map(name => ({ name }));
    } },
    ui: { toast: text => { toasts.push(text); } },
    prompt: { submit: args => { prompts.push(args); return extra.submit?.() ?? new Promise(() => {}); } },
    process: extra.old ? {} : {
      open: async ({ argv }) => {
        const one = { argv, sent: [], closed: false, pieces: [], wake: null };
        children.push(one);
        return { token: one, pid: 1 };
      },
      read: ({ token }) => new Promise((resolve, reject) => {
        const next = () => {
          if (token.closed) return reject(new Error('closed'));
          if (!token.pieces.length) { token.wake = next; return undefined; }
          token.wake = null;
          return resolve(token.pieces.shift());
        };
        next();
      }),
      send: async ({ token, text }) => { token.sent.push(text); },
      close: async ({ token }) => { token.closed = true; token.wake?.(); },
    },
  };
  const { register } = await import(moduleUrl.href + '?case=' + (serial += 1));
  register((event, matcher, handler) => {
    handlers.push({ event, matcher: handler ? matcher : {}, handler: handler ?? matcher });
  });
  const raise = async (event, e = {}, core = async seen => seen) => {
    const hooks = handlers.filter(one => one.event === event &&
      (one.matcher.tool === undefined || one.matcher.tool.test(e.tool)));
    assert.ok(hooks.length <= 1);
    const result = hooks.length ? await hooks[0].handler($, e, core) : e;
    await settle();
    return result;
  };
  const say = async (text, child = children.at(-1), stream = 'stdout') => {
    child.pieces.push({ stream, text });
    child.wake?.();
    await settle();
  };
  const exit = async (child = children.at(-1)) => {
    child.pieces.push({ exit: { code: 1, signal: null } });
    child.wake?.();
    await settle();
  };
  return { raise, say, exit, children, prompts, toasts, timers };
}

async function started(extra) {
  const host = await harness(extra);
  await host.raise('session.start', { isInteractive: true, cwd: '/x', surface: 'terminal' });
  return host;
}

test('an interactive session listens, and nothing else does', async () => {
  const host = await started();
  assert.deepEqual(host.children[0].argv,
    ['/bin/neosian', 'chat', 'wait', '--attached', '--agent', 'claude-code', '--session', 'native-1']);
  const headless = await harness();
  await headless.raise('session.start', { isInteractive: false, cwd: '/x', surface: null });
  await headless.raise('classic.SessionStart', { source: 'resume', session_id: 'native-2' });
  assert.equal(headless.children.length, 0);
  for (const extra of [{ old: true }, { bridge: '{"neosian":""}' }, { bridge: 'not json' }]) {
    const quiet = await started(extra);
    assert.equal(quiet.children.length, 0);
    assert.equal(quiet.timers.length, 0);
  }
});

test('a session without the chat tool is told nothing until it has it', async () => {
  const names = ['Read', 'mcp__neosian__memory', 'mcp__other__chat'];
  const host = await started({ tools: () => names });
  assert.equal(host.children.length, 0);
  await host.raise('turn.start', {});
  await host.raise('turn.complete', {});
  assert.equal(host.children.length, 0);
  // The person reconnected the server, which offers the tool now.
  names.push('mcp__neosian__chat');
  await host.raise('turn.complete', { agentId: 'sub' });
  assert.equal(host.children.length, 0);
  await host.raise('turn.complete', {});
  assert.equal(host.children.length, 1);
  assert.equal(host.children[0].argv.at(-1), 'native-1');
  await host.raise('turn.complete', {});
  assert.equal(host.children.length, 1);
  for (const extra of [{ noList: true }, { tools: () => ['mcp__neosian-memory__chat'] }]) {
    assert.equal((await started(extra)).children.length, 1);
  }
});

test('an idle session gets the notice at once, as the plugin and not the person', async () => {
  const host = await started();
  const notice = told(ROOM, 'Bo');
  await host.say(notice.slice(0, 30));
  assert.equal(host.prompts.length, 0);
  await host.say(notice.slice(30));
  assert.deepEqual(host.prompts, [{ text: JSON.parse(notice).notice }]);
});

test('a notice waits for the tool it names, and no longer than that', async () => {
  let ready;
  let slow = false;
  const host = await started({ connect: () =>
    slow ? new Promise(resolve => { ready = resolve; }) : { isConnected: true, server: 'neosian' } });
  slow = true;
  await host.say(told(ROOM, 'Bo') + told(OTHER, 'Cy'));
  assert.equal(host.prompts.length, 0);
  ready({ isConnected: true, server: 'neosian' });
  await settle();
  assert.equal(host.prompts.length, 1);
  assert.equal(host.prompts[0].text.split('\n\n').length, 2);

  // The turn that began meanwhile is not interrupted.
  await host.say(told(ROOM, 'Bo'));
  await host.raise('turn.start', {});
  ready({ isConnected: true, server: 'neosian' });
  await settle();
  assert.equal(host.prompts.length, 1);

  const without = await started({ connect: () => Promise.reject(new Error('no such server')) });
  await without.say(told(ROOM, 'Bo'));
  assert.equal(without.prompts.length, 1);
});

test('a session resumed with a notice waits for the tool, any other prompt does not', async () => {
  let asked = 0;
  const host = await started({ connect: () => { asked += 1; return { isConnected: true }; } });
  const before = asked;
  const prompt = { text: `${JSON.parse(told(ROOM, 'Bo')).notice}\nRead it.` };
  assert.deepEqual(await host.raise('prompt.submit', prompt), prompt);
  assert.equal(asked, before + 1);
  await host.raise('prompt.submit', { text: 'What is in my chats?' });
  assert.equal(asked, before + 1);
});

test('a busy session gets one notice for each chat when its turn is over', async () => {
  const host = await started();
  await host.raise('turn.start', {});
  await host.say(told(ROOM, 'Bo') + told(ROOM, 'Bo') + told(OTHER, 'Cy'));
  await host.raise('turn.complete', { agentId: 'sub', reason: 'answer' });
  assert.equal(host.prompts.length, 0);
  await host.raise('turn.complete', { reason: 'answer' });
  assert.equal(host.prompts.length, 1);
  assert.equal(host.prompts[0].text.split('\n\n').length, 2);
  assert.equal(host.prompts[0].wait, undefined);
  assert.equal(host.prompts[0].asUser, undefined);
});

test('a chat read during the turn needs no notice after it', async () => {
  const host = await started();
  const read = { tool: 'mcp__neosian__chat', command: 'read', chat: ROOM };
  await host.raise('turn.start', {});
  await host.say(told(ROOM, 'Bo') + told(OTHER, 'Cy'));
  await host.raise('tool.call', { ...read, before: 2 });
  await host.raise('tool.call', { ...read, command: 'send' });
  await host.raise('tool.call', read);
  await host.raise('turn.complete', { reason: 'answer' });
  assert.equal(host.prompts.length, 1);
  assert.equal(host.prompts[0].text, JSON.parse(told(OTHER, 'Cy')).notice);
  // What arrives after the reading is news again.
  await host.raise('turn.start', {});
  await host.raise('tool.call', read);
  await host.say(told(ROOM, 'Bo'));
  await host.raise('turn.complete', { reason: 'answer' });
  assert.equal(host.prompts.length, 2);
});

test('a chat that could not be read keeps its notice', async () => {
  const host = await started();
  const read = { tool: 'mcp__neosian__chat', command: 'read', chat: ROOM };
  for (const answer of [{ isError: true, result: null }, { deny: 'no' }]) {
    await host.raise('turn.start', {});
    await host.say(told(ROOM, 'Bo'));
    assert.equal(await host.raise('tool.call', read, async () => answer), answer);
    await host.raise('turn.complete', { reason: 'answer' });
  }
  assert.equal(host.prompts.length, 2);
  // So does one whose next message arrives while it is read.
  await host.raise('turn.start', {});
  await host.say(told(ROOM, 'Bo'));
  await host.raise('tool.call', read, async () => {
    await host.say(told(ROOM, 'Bob'));
    return { result: [] };
  });
  await host.raise('turn.complete', { reason: 'answer' });
  assert.equal(host.prompts.length, 3);
});

test('a contact who may not wake the session leaves a note on screen alone', async () => {
  const host = await started();
  await host.say(told(ROOM, 'Bo', false));
  assert.deepEqual([host.prompts.length, host.toasts], [0, ['New neosian message from Bo']]);
});

test('a reminder starts a turn in an idle session and is never kept for later', async () => {
  const host = await started();
  const notice = '[neosian reminder — message 1, occurrence 1, scope user:unit]';
  const due = line({ event: 'reminder', id: '1', notice });
  await host.raise('turn.start', { turnId: 't' });
  await host.say(due);
  await host.raise('turn.complete', { turnId: 't' });
  assert.deepEqual(host.prompts, []);
  await host.say(due);
  assert.deepEqual(host.prompts, [{ text: notice }]);
});

test('noise is not a notice', async () => {
  const host = await started();
  await host.say('not json\n[1]\nnull\n{"event":7}\n{"event":"message","wake":true}\n');
  await host.say(told(ROOM, 'Bo'), undefined, 'stderr');
  await host.say(line({ event: 'something later' }));
  assert.equal(host.prompts.length + host.toasts.length, 0);
});

test('use is told to the listener, a subagent is not use', async () => {
  const host = await started();
  await host.raise('turn.start', { agentId: 'sub' });
  await host.raise('turn.start', {});
  assert.deepEqual(host.children[0].sent, ['idle\n', '\n']);
});

test('the listener hears whether the session works, waits for its person or is idle', async () => {
  const host = await started();
  const { sent } = host.children[0];
  for (const status of ['busy', 'waiting', 'busy', 'idle', 'something later']) {
    await host.raise('session.state', { status });
  }
  assert.deepEqual(sent, ['idle\n', 'working\n', 'waiting\n', 'working\n', 'idle\n', 'idle\n']);
  // One that starts again says at once what the session does now.
  await host.raise('session.state', { status: 'busy' });
  await host.raise('classic.SessionStart', { source: 'clear', session_id: 'native-2' });
  await settle();
  assert.deepEqual(host.children[1].sent, ['working\n']);
});

test('a chat call names the session that listens, whatever the agent said', async () => {
  const host = await started();
  const call = { tool: 'mcp__neosian__chat', command: 'list' };
  assert.deepEqual(await host.raise('tool.call', call), call);
  await host.say(line({ event: 'ready', session: 'w-1' }));
  assert.equal((await host.raise('tool.call', call)).session, 'w-1');
  assert.equal((await host.raise('tool.call', { ...call, session: 'mine' })).session, 'w-1');
  const older = { ...call, tool: 'mcp__neosian-memory__chat' };
  assert.equal((await host.raise('tool.call', older)).session, 'w-1');
  const other = { tool: 'Bash', command: 'ls' };
  assert.deepEqual(await host.raise('tool.call', other), other);
});

test('boards and reminders are called by the session that listens too', async () => {
  const host = await started();
  const calls = ['mcp__neosian__board', 'mcp__neosian__messages', 'mcp__neosian-memory__messages']
    .map(tool => ({ tool, command: 'list', session: 'another' }));
  for (const call of calls) assert.deepEqual(await host.raise('tool.call', call), call);
  await host.say(line({ event: 'ready', session: 'w-1' }));
  for (const call of calls) {
    assert.deepEqual(await host.raise('tool.call', call), { ...call, session: 'w-1' });
  }
  for (const tool of ['mcp__neosian__memory', 'mcp__other__messages', 'mcp__neosian__messages_all']) {
    const call = { tool, command: 'list', session: 'another' };
    assert.deepEqual(await host.raise('tool.call', call), call);
  }
  // Only reading the chat itself takes its notice away.
  await host.raise('turn.start', {});
  await host.say(told(ROOM, 'Bo'));
  for (const call of calls) await host.raise('tool.call', { ...call, command: 'read', chat: ROOM });
  await host.raise('turn.complete', { reason: 'answer' });
  assert.equal(host.prompts.length, 1);
  // Nor do they make a session one that can read chats.
  const without = await started({ tools: () => ['mcp__neosian__board', 'mcp__neosian__messages'] });
  assert.equal(without.children.length, 0);
});

test('another conversation in the same process gets its own listener', async () => {
  const host = await started();
  await host.raise('turn.start', {});
  await host.say(told(ROOM, 'Bo'));
  await host.raise('classic.SessionStart', { source: 'clear', session_id: 'native-2' });
  assert.equal(host.children[0].closed, true);
  assert.equal(host.children[1].argv.at(-1), 'native-2');
  await host.raise('turn.complete', { reason: 'answer' });
  assert.equal(host.prompts.length, 0);
  await host.raise('classic.SessionStart', { source: 'compact', session_id: 'native-2' });
  assert.equal(host.children.length, 2);
});

test('a listener that died is started again, one that was stopped is not', async () => {
  const host = await started();
  for (let time = 1; time <= 6; time += 1) {
    await host.exit();
    if (time > 5) break;
    assert.equal(host.timers.length, time);
    host.timers.at(-1).fn();
    await settle();
  }
  assert.deepEqual([host.children.length, host.timers.length], [6, 5]);
  const stopped = await started();
  await stopped.say(line({ event: 'stopped', reason: 'signed out' }));
  await stopped.exit();
  assert.equal(stopped.timers.length, 0);
});

test('the listener ends with the session', async () => {
  const host = await started();
  await host.raise('session.end', { reason: 'other' });
  assert.equal(host.children[0].closed, true);
  assert.equal(host.timers.length, 0);
});

test('a refused prompt does not stop the listener', async () => {
  const host = await started({ submit: () => Promise.reject(new Error('refused')) });
  await host.say(told(ROOM, 'Bo'));
  await host.say(told(OTHER, 'Cy'));
  assert.equal(host.prompts.length, 2);
});
