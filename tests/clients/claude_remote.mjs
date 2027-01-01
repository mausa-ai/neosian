// Execute the shipped remote control plugin with a deterministic public-host
// double, without a Claude installation, a neosian binary or a network.
import assert from 'node:assert/strict';
import { test } from 'node:test';

const moduleUrl = new URL('../../assets/clients/claude-remote/hooks/register.js', import.meta.url);
let serial = 0;
const settle = async () => { for (let turn = 0; turn < 60; turn += 1) await Promise.resolve(); };
const line = value => JSON.stringify(value) + '\n';

async function harness(extra = {}) {
  const handlers = [];
  const children = [];
  const held = []; // Processes that say nothing: a question waits on one.
  const prompts = [];
  const statuses = [];
  const timers = [];
  const aborted = [];
  const commands = [];
  const $ = {
    plugin: { root: '/plugin' },
    clock: { after: (ms, fn) => { timers.push({ ms, fn }); return { cancel: () => {} }; } },
    session: { id: async () => 'native-1', ...(extra.messages && { messages: extra.messages }) },
    turn: { abort: async ({ turnId }) => { aborted.push(turnId); } },
    command: {
      list: async () => [{ name: 'compact', source: 'builtin' }, { name: 'model', source: 'builtin' },
        { name: 'context', source: 'builtin' }, { name: 'greet', source: 'user' }],
      run: async args => { commands.push(args); return extra.command?.(args) ?? {}; },
    },
    fs: { read: async () => extra.bridge ?? '{"neosian":"/bin/neosian"}' },
    ui: { status: text => { statuses.push(text); } },
    prompt: { submit: args => { prompts.push(args); return extra.submit?.(args) ?? new Promise(() => {}); },
      ...(extra.media && { media: extra.media }) },
    process: extra.old ? {} : {
      open: async ({ argv }) => {
        const one = { argv, sent: [], closed: false, reading: false, pieces: [], wake: null };
        if (argv[2] === 'hold' && extra.fast) throw new Error('unknown');
        (argv[2] === 'hold' ? held : children).push(one);
        return { token: one, pid: 1 };
      },
      read: ({ token }) => new Promise((resolve, reject) => {
        token.reading = true;
        const next = () => {
          if (token.closed) return reject(new Error('closed'));
          if (!token.pieces.length) { token.wake = next; return undefined; }
          token.wake = null;
          return resolve(token.pieces.shift());
        };
        next();
      }),
      send: async ({ token, text }) => {
        if (token.closed) throw new Error('closed');
        token.sent.push(JSON.parse(text));
      },
      close: async ({ token }) => { token.closed = true; token.wake?.(); },
    },
  };
  const { register } = await import(moduleUrl.href + '?case=' + (serial += 1));
  register((event, handler) => { handlers.push({ event, handler }); });
  const raise = (event, e = {}, core = async seen => seen) => {
    const hooks = handlers.filter(one => one.event === event);
    assert.equal(hooks.length, 1, event);
    core.signal ??= extra.signal;
    return hooks[0].handler($, e, core);
  };
  const run = async (...args) => { const result = await raise(...args); await settle(); return result; };
  const say = async (value, child = children.at(-1)) => {
    child.pieces.push({ stream: 'stdout', text: line(value) });
    child.wake?.();
    await settle();
  };
  const exit = async (child = children.at(-1)) => {
    child.pieces.push({ exit: { code: 1, signal: null } });
    child.wake?.();
    await settle();
  };
  const sent = () => children.at(-1).sent.splice(0);
  return { raise, run, say, exit, sent, children, held, prompts, statuses, timers, aborted, commands };
}

async function started(extra) {
  const host = await harness(extra);
  await host.run('session.start', { isInteractive: true, cwd: '/work/shop', surface: 'terminal' });
  await host.say({ event: 'ready', status: 'on' });
  return host;
}

/** Claude Code asks, and waits as its dialog does. Without an answer it stays open. */
async function asked(host, tool, input, own) {
  const box = {};
  void host.raise('classic.PermissionRequest', { tool_name: tool, tool_input: input }, async () => own)
    .then(result => { box.result = result; });
  await settle();
  return box;
}

const OWN = { kind: 'plugin', name: 'neosian-remote', asUser: true };
/** Claude Code reads a prompt. A plugin does not hear of it when it submitted that itself. */
const reads = async (host, text, origin = OWN) => {
  if (origin !== OWN) await host.run('prompt.submit', { text, origin });
  await host.run('session.append', { door: 'prompt', origin, message: { type: 'user', content: [{ type: 'text', text }] } });
};
const over = (host, turnId, more = {}) => host.run('turn.complete', { turnId, reason: 'answer', isAborted: false, ...more });
const begun = host => host.sent().filter(one => one.kind === 'start' && one.begun).map(one => one.begun);

test('only an interactive session is attached', async () => {
  const host = await started();
  assert.deepEqual(host.children[0].argv, ['/bin/neosian', 'remote', 'attach', '--agent',
    'claude-code', '--session', 'native-1', '--folder', '/work/shop']);
  assert.deepEqual(host.statuses, ['on']);
  const headless = await harness();
  await headless.run('session.start', { isInteractive: false, cwd: '/x', surface: null });
  assert.equal(headless.children.length, 0);
  for (const extra of [{ old: true }, { bridge: '{"neosian":""}' }, { bridge: 'no' }]) {
    const quiet = await harness(extra);
    await quiet.run('session.start', { isInteractive: true, cwd: '/x', surface: 'terminal' });
    assert.equal(quiet.children.length + quiet.timers.length, 0);
  }
});

test('what was said before comes first, and an older Claude Code goes on without it', async () => {
  const long = 'x'.repeat(9000);
  const asked = [];
  const host = await harness({ messages: async args => { asked.push(args); return [
    { role: 'user', text: 'Fix it', toolUses: [] },
    { role: 'assistant', text: 'I look.', toolUses: [
      { tool_use_id: 'c', tool: 'Bash', input: { command: 'make' }, text: long },
      { tool_use_id: 'd', tool: 'Read', input: { file_path: '/work/shop/a.py' }, text: 'no', isError: true }] },
    { role: 'user', text: '', toolUses: [], toolResults: [] },
  ]; } });
  await host.run('session.start', { isInteractive: true, cwd: '/work/shop', surface: 'terminal' });
  await host.run('turn.start', { turnId: 't1', text: 'More' });
  assert.deepEqual(asked, [{ last: 400 }]);
  assert.deepEqual(host.sent(), [
    { kind: 'before', all: [
      { from: 'terminal', text: 'Fix it' },
      { from: 'agent', text: 'I look.' },
      { tool: 'Bash', detail: 'make', output: 'x'.repeat(2000), ok: true },
      { tool: 'Read', detail: 'a.py', output: 'no', ok: false },
    ] },
    { kind: 'start', begun: null },
  ]);
  // The oldest is left out where all of it is more than a page reads.
  const much = await harness({ messages: async () => Array.from({ length: 400 }, (_, n) => ({ role: 'user', text: `${n} ${long}`, toolUses: [] })) });
  await much.run('session.start', { isInteractive: true, cwd: '/work/shop', surface: 'terminal' });
  const [{ all }] = much.sent();
  assert.ok(all.length > 100 && all.length < 140);
  assert.match(all.at(-1).text, /^399 /);
  for (const messages of [async () => ({ deny: 'no' }), async () => { throw new Error('unknown'); }]) {
    const quiet = await harness({ messages });
    await quiet.run('session.start', { isInteractive: true, cwd: '/work/shop', surface: 'terminal' });
    assert.deepEqual([quiet.children.length, quiet.sent()], [1, []]);
  }
});

test('the person’s prompt enters as theirs, and is told once', async () => {
  const host = await started();
  await host.say({ do: 'prompt', id: 'a', text: 'Fix it' });
  assert.deepEqual(host.prompts, [{ text: 'Fix it', asUser: true }]);
  await reads(host, 'Fix it');
  await host.run('turn.start', { turnId: 't1', text: 'Fix it' });
  assert.deepEqual(host.sent(), [
    { kind: 'said', id: 'a', text: 'Fix it', from: 'remote', later: false },
    { kind: 'start', begun: 'a' },
    { kind: 'start', begun: null },
  ]);
  await host.say({ do: 'prompt', id: 'b', text: 'And that' });
  await over(host, 't1');
  assert.deepEqual(host.sent(), [
    { kind: 'said', id: 'b', text: 'And that', from: 'remote', later: true },
    { kind: 'end', stopped: false },
  ]);
  await reads(host, 'And that');
  assert.deepEqual(host.sent(), [{ kind: 'start', begun: 'b' }]);
});

test('prompts sent together stand in their order, the later ones as waiting', async () => {
  const host = await started();
  await host.say({ do: 'prompt', id: 'a', text: 'One' });
  await host.say({ do: 'prompt', id: 'b', text: '/greet dear Ada' });
  await host.say({ do: 'prompt', id: 'c', text: 'Two' });
  assert.deepEqual(host.sent().map(one => [one.id, one.later]), [['a', false], ['b', true], ['c', true]]);
  await reads(host, 'One');
  await host.run('turn.start', { turnId: 't1', text: 'One' });
  await over(host, 't1');
  // Claude Code names the command in the turn that it begins.
  await host.run('turn.start', { turnId: 't2',
    text: '<command-message>greet</command-message>\n<command-name>/greet</command-name>\n<command-args>dear Ada</command-args>' });
  await over(host, 't2');
  await reads(host, 'Two');
  await host.run('turn.start', { turnId: 't3', text: 'Two' });
  assert.deepEqual(begun(host), ['a', 'b', 'c']);
});

test('one that is to go in now comes into the turn that runs', async () => {
  const host = await started();
  await host.run('turn.start', { turnId: 't1', text: 'Fix the tests' });
  await host.say({ do: 'prompt', id: 'p1', text: 'Skip the docs', now: true });
  assert.deepEqual(host.prompts, [{ text: 'Skip the docs', asUser: true, wait: false }]);
  host.sent();
  // It is read between two steps, and the turn goes on.
  await host.run('session.append', { door: 'delivery', origin: OWN,
    message: { type: 'attachment', name: 'queued_command', content: [{ type: 'text', text: '<note>\nSkip the docs\n</note>' }] } });
  assert.deepEqual(host.sent(), [{ kind: 'start', begun: 'p1' }]);
  await host.say({ do: 'prompt', id: 'p2', text: 'Then that', now: false });
  assert.deepEqual(host.prompts.at(-1), { text: 'Then that', asUser: true });
});

test('after a stop, all that waited is read in one turn', async () => {
  const host = await started();
  await host.run('turn.start', { turnId: 't1', text: 'Long' });
  await host.say({ do: 'prompt', id: 'a', text: 'One' });
  await host.say({ do: 'prompt', id: 'b', text: 'Two' });
  await host.say({ do: 'stop' });
  assert.deepEqual(host.aborted, ['t1']);
  await over(host, 't1', { reason: 'aborted', isAborted: true });
  assert.deepEqual(begun(host), []);
  await reads(host, 'One');
  await reads(host, 'Two');
  await host.run('turn.start', { turnId: 't2', text: 'Two' }); // It names only the last.
  assert.deepEqual(begun(host), ['a', 'b']);
  await over(host, 't2');
  await host.say({ do: 'prompt', id: 'c', text: 'Three' });
  assert.equal(host.sent().at(-1).later, false);
});

test('what is typed while the agent works is told when it is read', async () => {
  const host = await started();
  const typed = text => host.run('prompt.submit', { text, turnId: 't1', origin: { kind: 'composer' } });
  const row = (text, more = {}) => host.run('session.append', { door: 'delivery', origin: { kind: 'composer' },
    message: { type: 'attachment', name: 'queued_command', content: [{ type: 'text', text: `<note>\n${text}\n</note>` }] }, ...more });
  await host.run('turn.start', { turnId: 't1', text: 'Long' });
  host.sent();
  await typed('Also this');
  await typed('/greet dear Ada');
  await typed('Taken back');
  await row('Also this', { agentId: 'sub' });
  await row('Also this', { door: 'queue' });
  assert.deepEqual(host.sent(), []);
  await row('Also this');
  await row('Also this');
  await row('<command-name>/greet</command-name>');
  assert.deepEqual(host.sent().map(one => [one.text, one.from, one.later]),
    [['Also this', 'terminal', false], ['/greet dear Ada', 'terminal', false]]);
  await over(host, 't1');
  host.sent();
  await reads(host, 'Taken back, and changed', { kind: 'composer' });
  assert.deepEqual(host.sent().map(one => one.text), ['Taken back, and changed']);
});

test('a command runs as one, and only if the page can see it end', async () => {
  const command = ({ command: name }) => (name === 'context' ? { context: ['# 8 %', 'of it'] } : {});
  const host = await started({ command });
  await host.say({ do: 'prompt', id: 'a', text: '/context' });
  const told = host.sent();
  assert.deepEqual(host.commands, [{ command: 'context', args: '' }]);
  assert.deepEqual(told.map(one => one.kind), ['said', 'start', 'start', 'text', 'end']);
  assert.equal(told[3].add, '# 8 %\n\nof it');
  // One that shows nothing ends as well, a moment later.
  await host.say({ do: 'prompt', id: 'b', text: '/compact keep the plan' });
  assert.deepEqual(host.commands[1], { command: 'compact', args: 'keep the plan' });
  host.timers.at(-1).fn();
  await settle();
  assert.deepEqual(host.sent().map(one => one.kind), ['said', 'start', 'start', 'end']);
  await host.say({ do: 'prompt', id: 'c', text: '/model opus' });
  await host.say({ do: 'prompt', id: 'd', text: '/nothing' });
  await host.say({ do: 'prompt', id: 'e', text: '/' });
  const why = host.sent().filter(one => one.kind === 'refused').map(one => one.why);
  assert.deepEqual(why, ['terminal', 'unknown', 'unknown']);
  assert.equal(host.commands.length, 2);
  assert.equal(host.prompts.length, 0);
  // Nothing waits any more.
  await host.say({ do: 'prompt', id: 'f', text: 'Go on' });
  assert.equal(host.sent()[0].later, false);
});

test('a prompt that begins with a path is a prompt', async () => {
  const host = await started({ command: () => ({ text: 'ran' }) });
  const texts = ['/Users/ada/app.py review this', '/etc/hosts', '//example.org/a what is this?', '/a/b\nand /context'];
  for (const [id, text] of texts.entries()) await host.say({ do: 'prompt', id: String(id), text });
  assert.deepEqual(host.prompts, texts.map(text => ({ text, asUser: true })));
  assert.deepEqual([host.commands, host.sent().filter(one => one.kind === 'refused')], [[], []]);
  // A path behind the name belongs to the command, on one line or on several.
  await host.say({ do: 'prompt', id: 'c', text: '/compact keep /etc/hosts' });
  await host.say({ do: 'prompt', id: 'd', text: '/compact\n/etc/hosts\nand the plan' });
  assert.deepEqual(host.commands.map(one => one.args), ['keep /etc/hosts', '/etc/hosts\nand the plan']);
  assert.equal(host.prompts.length, texts.length);
});

test('a command given at the terminal is on the page too', async () => {
  const host = await started();
  await host.run('command.run', { command: 'compact', args: '', origin: { kind: 'composer' } }, async () => ({ text: 'Compacted' }));
  assert.deepEqual(host.sent().map(one => one.text ?? one.add ?? one.kind), ['/compact', 'start', 'Compacted', 'end']);
});

test('a prompt that does not enter is said to be refused', async () => {
  const host = await started({ submit: async ({ text }) => {
    if (text === 'throws') throw new Error('no');
    return { drop: 'a hook of the person' };
  } });
  await host.say({ do: 'prompt', id: 'a', text: 'drops' });
  await host.say({ do: 'prompt', id: 'b', text: 'throws' });
  const why = host.sent().filter(one => one.kind === 'refused').map(one => one.why);
  assert.deepEqual(why, ['a hook of the person', 'no']);
});

test('what began a turn is named, and nobody else speaks as the person', async () => {
  const host = await started();
  const from = async (origin, more = {}) => {
    await host.run('prompt.submit', { text: 'Hello', origin, ...more });
    return host.sent().map(one => one.from);
  };
  assert.deepEqual(await from({ kind: 'composer' }), ['terminal']);
  assert.deepEqual(await from({ kind: 'plugin', name: 'neosian-chat' }), ['other']);
  assert.deepEqual(await from({ kind: 'plugin', name: 'x', asUser: true }), ['other']);
  assert.deepEqual(await from({ kind: 'task-notification' }, { isMeta: true }), ['other']);
  assert.deepEqual(await from({ kind: 'unclassified' }, { isMeta: true }), []);
  assert.deepEqual(await from(undefined), ['other']);
});

test('the page answers what Claude Code asks, with exactly that answer', async () => {
  const host = await started();
  const input = { command: 'rm x', description: 'Remove x', run_in_background: false, dangerouslyDisableSandbox: true };
  const yes = await asked(host, 'Bash', input);
  const [ask] = host.sent();
  assert.deepEqual({ ...ask, id: 0 }, { kind: 'ask', tool: 'Bash', detail: 'rm x', before: null,
    change: null, more: 'dangerouslyDisableSandbox: true', why: 'Remove x', plan: false,
    questions: null, id: 0 });
  await host.say({ do: 'answer', id: 'another', allow: true });
  assert.equal(yes.result, undefined);
  await host.say({ do: 'answer', id: ask.id, allow: true, answers: null });
  assert.deepEqual(yes.result, { decision: { behavior: 'allow' } });
  assert.deepEqual(host.sent(), [{ kind: 'answered', id: ask.id, by: 'remote', allow: true, answers: null }]);

  const no = await asked(host, 'Bash', input);
  const [second] = host.sent();
  assert.notEqual(second.id, ask.id);
  // An answer that is not a clear yes is a no, and the first one counts.
  await host.say({ do: 'answer', id: second.id, allow: 'true', message: 'Refused.' });
  await host.say({ do: 'answer', id: second.id, allow: true });
  assert.deepEqual(no.result, { decision: { behavior: 'deny', message: 'Refused.' } });
  assert.equal(host.sent().length, 1);
});

test('a file of the page is read without a question, and nothing else is', async () => {
  const host = await started();
  const path = '/home/ada/.neosian/given/1/shot.png';
  await host.say({ do: 'prompt', id: 'a', text: `Look\n\nFiles from the person, on this computer:\n${path}`, files: [path], pictures: [path] });
  const read = await asked(host, 'Read', { file_path: path });
  assert.deepEqual(read.result, { decision: { behavior: 'allow' } });
  assert.deepEqual(host.sent().map(one => one.kind), ['said']);
  // The person's own rules come first.
  const own = { decision: { behavior: 'deny', message: 'Never.' } };
  assert.equal((await asked(host, 'Read', { file_path: path }, own)).result, own);
  for (const [tool, input] of [['Write', { file_path: path, content: 'x' }], ['Bash', { command: `cat ${path}` }],
    ['Read', { file_path: path + '/../../../config.toml' }], ['Read', { file_path: '/home/ada/.ssh/id' }]]) {
    assert.equal((await asked(host, tool, input)).result, undefined, tool);
  }
  assert.equal(host.sent().filter(one => one.kind === 'ask').length, 4);
});

test('what the person attached elsewhere comes with their prompt', async () => {
  const calls = [];
  const whole = Buffer.from('a picture of some length').toString('base64');
  const media = async ({ id, offset }) => {
    calls.push([id, offset]);
    if (id === 'gone') return { deny: 'no submission' };
    if (id === 'odd') throw new Error('no');
    return offset ? { type: 'image', base64: whole.slice(16) } : { type: 'image', base64: whole.slice(0, 16), next: 12 };
  };
  const host = await started({ media });
  const attachments = [{ type: 'image', id: 'one', filename: 'sign-in.png' }, { type: 'document', id: 'two', filename: 'plan.pdf' },
    { type: 'image', id: 'gone' }, { type: 'image', id: 'odd' }, { type: 'image' }];
  let entered;
  await host.run('prompt.submit', { text: 'Look', origin: { kind: 'bridge' }, attachments }, async e => { entered = e; return e; });
  assert.deepEqual(calls.filter(([id]) => id === 'one'), [['one', 0], ['one', 12]]);
  const [picture, said, ...more] = host.sent();
  assert.deepEqual(more, []);
  assert.deepEqual(picture, { kind: 'picture', of: said.with[0].of, data: whole });
  assert.deepEqual(said.with.map(one => one.name), ['sign-in.png', 'plan.pdf', '', '', '']);
  assert.equal(said.text, 'Look');
  assert.equal(entered.attachments, attachments);
  // While it works, they come once the prompt is read. A picture can stand alone.
  await host.run('turn.start', { turnId: 't1', text: 'Look' });
  host.sent();
  await host.run('prompt.submit', { text: '', turnId: 't1', origin: { kind: 'composer' }, attachments: attachments.slice(0, 1) });
  assert.deepEqual(host.sent(), []);
  await host.run('session.append', { door: 'delivery', message: { content: [{ type: 'image' }] } });
  assert.deepEqual(host.sent().map(one => one.kind), ['picture', 'said']);
  // An older Claude Code has no way to read them.
  const older = await started();
  await older.run('prompt.submit', { text: 'Look', origin: { kind: 'composer' }, attachments: attachments.slice(0, 1) });
  assert.deepEqual(older.sent().map(one => [one.kind, one.with?.length]), [['said', 1]]);
});

test('a question waits as long as the person needs', async () => {
  // Claude Code counts the time a hook spends outside of its calls, and lets go of it.
  const host = await started();
  const box = await asked(host, 'Bash', { command: 'a' });
  assert.deepEqual(host.held.map(one => [one.argv, one.reading, one.closed]),
    [[['/bin/neosian', 'remote', 'hold'], true, false]]);
  await host.say({ do: 'answer', id: host.sent()[0].id, allow: true });
  assert.deepEqual(box.result, { decision: { behavior: 'allow' } });
  assert.equal(host.held[0].closed, true);
  // An answer at the terminal ends the wait too.
  await asked(host, 'Bash', { command: 'b' });
  await host.run('tool.run', { tool: 'Bash', command: 'b' });
  assert.deepEqual(host.held.map(one => one.closed), [true, true]);
});

test('a question that Claude Code let go of can no longer be answered here', async () => {
  const ends = new AbortController();
  const host = await started({ fast: true, signal: ends.signal });
  const box = await asked(host, 'Bash', { command: 'a' });
  const [{ id }] = host.sent();
  ends.abort();
  await settle();
  assert.deepEqual(host.sent(), [{ kind: 'answered', id, by: 'elsewhere', allow: null, answers: null }]);
  await host.say({ do: 'answer', id, allow: true });
  assert.deepEqual([host.sent(), box.result], [[], undefined]);
});

test('files, plans and questions are asked with all that decides', async () => {
  const host = await started();
  const ask = async (tool, input) => { await asked(host, tool, input); return host.sent()[0]; };
  const edit = await ask('Edit', { file_path: '/work/shop/a.js', old_string: 'a', new_string: '', replace_all: true });
  assert.deepEqual([edit.detail, edit.before, edit.change, edit.more], ['a.js', 'a', '', 'replace_all: true']);
  const outside = await ask('Write', { file_path: '/work/shop/../../etc/x', content: 'b' });
  assert.deepEqual([outside.detail, outside.change], ['/work/shop/../../etc/x', 'b']);
  const plan = await ask('ExitPlanMode', { plan: '# Do it' });
  assert.deepEqual([plan.plan, plan.detail, plan.more], [true, '# Do it', '']);
  // What comes with a plan or a question is agreed to with it.
  const wide = await ask('ExitPlanMode', { plan: '# Do it', allowedPrompts: [{ tool: 'Bash', prompt: 'delete' }], remote: false });
  assert.deepEqual([wide.plan, wide.detail, wide.more], [true, '# Do it', 'allowedPrompts: [{"tool":"Bash","prompt":"delete"}]']);
  const questions = [{ question: 'Colour?', multiSelect: false, options: [{ label: 'Red' }] }];
  const asks = await ask('AskUserQuestion', { questions, plan: 'x', description: 'why', metadata: { source: 'y' }, off: false });
  assert.deepEqual([asks.questions.length, asks.plan, asks.why, asks.more], [1, false, 'why', 'plan: "x", metadata: {"source":"y"}']);
  const other = await ask('mcp__a__b', { one: 1, description: 'x' });
  assert.deepEqual([other.detail, other.why], ['{\n  "one": 1\n}', 'x']);
});

test('the person’s answers to a question go back with it', async () => {
  const host = await started();
  const questions = [{ question: 'Colour?', header: 'C', multiSelect: false,
    options: [{ label: 'Blue', description: 'Calm' }, { label: 'Red' }] }];
  const box = await asked(host, 'AskUserQuestion', { questions });
  const [ask] = host.sent();
  assert.deepEqual(ask.questions, [{ question: 'Colour?', multiSelect: false,
    options: [{ label: 'Blue', description: 'Calm' }, { label: 'Red' }] }]);
  await host.say({ do: 'answer', id: ask.id, allow: true, answers: { 'Colour?': 'Red' } });
  assert.deepEqual(box.result.decision,
    { behavior: 'allow', updatedInput: { questions, answers: { 'Colour?': 'Red' } } });
  assert.deepEqual(host.sent()[0].answers, ['Red']);
});

test('the terminal’s answer closes the question here, and only that one', async () => {
  const host = await started();
  const one = await asked(host, 'Bash', { command: 'a' });
  const two = await asked(host, 'Bash', { command: 'b' });
  const [first, second] = host.sent();
  // Another call that needed no answer runs meanwhile.
  await host.run('tool.run', { tool: 'Bash', command: 'ls', tool_use_id: '0' });
  assert.deepEqual(host.sent(), []);
  await host.run('tool.run', { tool: 'Bash', command: 'a', tool_use_id: '1' });
  assert.deepEqual(host.sent(), [{ kind: 'answered', id: first.id, by: 'elsewhere', allow: null, answers: null }]);
  assert.equal(one.result, undefined);
  assert.equal(two.result, undefined);
  // Refused there: the call ends without having run.
  await host.run('tool.call', { tool: 'Bash', command: 'b', tool_use_id: '2' }, async () => ({ deny: 'No.' }));
  const told = host.sent();
  assert.deepEqual(told.map(event => event.kind), ['tool', 'answered', 'done']);
  assert.equal(told[1].id, second.id);
  assert.deepEqual([told[2].ok, told[2].output], [false, 'No.']);
  await host.say({ do: 'answer', id: second.id, allow: true });
  assert.deepEqual(host.sent(), []);
});

test('terminal and page in the same moment: one answer, for its own question', async () => {
  const host = await started();
  for (let time = 0; time < 100; time += 1) {
    const command = 'step ' + time;
    const box = await asked(host, 'Bash', { command });
    const { id } = host.sent()[0];
    const page = () => host.say({ do: 'answer', id, allow: false, message: 'No.' });
    const terminal = () => host.run('tool.run', { tool: 'Bash', command });
    await Promise.all(time % 2 ? [page(), terminal()] : [terminal(), page()]);
    const told = host.sent();
    assert.equal(told.length, 1);
    assert.equal(told[0].id, id);
    assert.equal(box.result?.decision !== undefined, told[0].by === 'remote');
  }
});

test('without the process nothing is allowed and the terminal has the question', async () => {
  const host = await started();
  const box = await asked(host, 'Bash', { command: 'a' }, { reason: 'own' });
  host.sent();
  await host.exit();
  assert.equal(box.result, undefined);
  assert.equal(host.statuses.at(-1), undefined);
  const after = await asked(host, 'Bash', { command: 'a' }, { reason: 'own' });
  assert.deepEqual(after.result, { reason: 'own' });
  // It comes back soon, and after that with a long pause, unless it said why it stopped.
  const again = host.timers.findIndex(one => one.ms === 2000);
  assert.ok(again >= 0);
  host.timers.splice(again, 1)[0].fn();
  await settle();
  assert.equal(host.children.length, 2);
  // The question is on the page again, and its answer counts.
  const open = host.sent().filter(one => one.kind === 'ask');
  assert.deepEqual(open.map(one => one.detail), ['a']);
  await host.say({ do: 'answer', id: open[0].id, allow: true });
  assert.deepEqual(box.result, { reason: 'own', decision: { behavior: 'allow' } });
  await host.exit();
  assert.equal(host.timers.filter(one => one.ms === 60000).length, 1);
  const off = await started();
  const left = await asked(off, 'Bash', { command: 'a' }, { reason: 'own' });
  await off.say({ event: 'stopped', reason: 'off' });
  await off.exit();
  assert.deepEqual(left.result, { reason: 'own' });
  assert.equal(off.timers.filter(one => one.ms >= 2000).length, 0);
});

test('the person’s own hooks decide first', async () => {
  const host = await started();
  const box = await asked(host, 'Bash', { command: 'a' }, { decision: { behavior: 'deny' } });
  assert.deepEqual(box.result, { decision: { behavior: 'deny' } });
  assert.deepEqual(host.sent(), []);
});

test('a turn is followed step by step, without its subagents', async () => {
  const host = await started();
  await host.run('turn.start', { turnId: 't', text: 'Go' });
  const step = async (e, ...texts) => {
    const pieces = async function* () {
      for (const text of texts) yield { kind: 'text', text };
      return 'done';
    };
    const all = host.raise('turn.step', { turnId: 't', index: 0, model: 'opus', ...e }, pieces);
    let piece = await all.next();
    while (!piece.done) piece = await all.next();
    assert.equal(piece.value, 'done');
    await settle();
  };
  await step({}, 'Good ', 'day');
  await step({ agentId: 'sub' }, 'hidden');
  await host.run('tool.call', { agentId: 'sub', tool: 'Bash', command: 'x', tool_use_id: '1' });
  await host.run('tool.call', { tool: 'Read', file_path: '/work/shop/b.js', tool_use_id: '2' },
    async () => ({ text: 'inside' }));
  // What the agent looks at goes along; what a subagent looks at, or nobody got, does not.
  const image = { type: 'image', file: { base64: 'AAAA', type: 'image/png' } };
  const parts = [{ type: 'text', text: 'Shot' }, { type: 'image', source: { type: 'base64', media_type: 'image/png', data: 'BBBB' } }];
  await host.run('tool.call', { agentId: 'sub', tool: 'Read', file_path: '/work/shop/a.png', tool_use_id: '3' }, async () => ({ result: image }));
  await host.run('tool.call', { tool: 'Read', file_path: '/work/shop/a.png', tool_use_id: '4' }, async () => ({ result: image }));
  await host.run('tool.call', { tool: 'mcp__browser__shot', tool_use_id: '5' }, async () => ({ result: parts }));
  await host.run('tool.call', { tool: 'Read', file_path: '/work/shop/a.png', tool_use_id: '6' }, async () => ({ deny: 'No.', result: image }));
  const begun = host.sent();
  const looked = begun.filter(one => one.kind === 'picture' || (one.kind === 'done' && one.id > '2'));
  assert.deepEqual(looked.map(one => [one.kind, one.of ?? one.id, one.data]), [
    ['picture', '4', 'AAAA'], ['done', '4', undefined],
    ['picture', '5', 'BBBB'], ['done', '5', undefined], ['done', '6', undefined],
  ]);
  await host.say({ do: 'stop' });
  assert.deepEqual(host.aborted, ['t']);
  await host.run('turn.complete', { turnId: 't', reason: 'aborted', isAborted: true });
  await host.say({ do: 'stop' });
  assert.deepEqual(host.aborted, ['t']);
  const rest = begun.filter(one => !['4', '5', '6'].includes(one.of ?? one.id));
  assert.deepEqual([...rest, ...host.sent()], [
    { kind: 'start', begun: null },
    { kind: 'model', model: 'opus' },
    { kind: 'text', step: 't:0', add: 'Good day' },
    { kind: 'tool', id: '2', tool: 'Read', detail: 'b.js' },
    { kind: 'done', id: '2', ok: true, output: 'inside' },
    { kind: 'end', stopped: true },
  ]);
});

test('another conversation in the same window is another session', async () => {
  const host = await started();
  await host.run('classic.SessionStart', { source: 'clear', session_id: 'native-2' });
  assert.equal(host.children.length, 2);
  assert.equal(host.children[0].closed, true);
  assert.equal(host.children[1].argv[6], 'native-2');
  await host.run('classic.SessionStart', { source: 'compact', session_id: 'native-2' });
  await host.run('classic.SessionStart', { source: 'resume', session_id: '../x y' });
  assert.equal(host.children.length, 2);
  await host.run('session.end', {});
  assert.ok(host.children.every(one => one.closed));
});
