// One open session that its person can direct from their host's page as well, for
// the agents whose extensions run in Node or Bun. The process and its connection
// belong to `neosian remote attach`; the turn, the question and every permission
// belong to the agent. The one way in is the pipe from that process.
import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";

const SOON = 2000; // A process that ended by accident is started again after this,
const AGAIN = 60000; // and after this when it does not last.
const TRIES = 5;
const LONGEST = 1 << 20;
const SHOWN = 8000; // The process shortens what the page shows; this only spares the pipe.
const PATIENCE = 3000; // How long the agent may take to find what was said before.
const PIECE = 250; // How often what the agent says is passed on, in milliseconds.

const MAIN = ["command", "filePath", "file_path", "path", "url"];
const BEFORE = ["oldString", "old_string", "oldText"];
const AFTER = ["newString", "new_string", "newText", "content", "patchText"];

const isText = (value) => typeof value === "string" && value !== "";
export const shorter = (text) => (text.length > SHOWN ? text.slice(0, SHOWN) : text);

/** A file of the project by its name there; any other by its whole path. */
function named(path, folder) {
  const inside = path.startsWith(folder + "/") && !path.includes("/../");
  return inside ? path.slice(folder.length + 1) : path;
}

/** What a call does, in few words, for the list of steps. */
export function detail(input = {}, folder = "") {
  const found = [...MAIN, "pattern", "query", "description"].find((key) => isText(input[key]));
  const first = input.questions?.[0]?.question;
  return shorter(found ? named(input[found], folder) : isText(first) ? first : "");
}

const LARGEST = 28e6; // Characters of one picture. The process takes no larger one.
/** The pictures among the parts of a result, as base64, however its agent writes them. */
export function pictures(content) {
  if (!Array.isArray(content)) return [];
  return content.flatMap((part) => {
    const address = [part?.uri, part?.url, part?.source?.uri, part?.source?.url].find(isText) ?? "";
    const [, inside] = /^data:image\/[a-z+.-]+;base64,(.+)$/s.exec(address) ?? [];
    const data = part?.type === "image" ? [part.data, part.source?.data].find(isText) ?? inside : inside;
    return data && data.length <= LARGEST ? [data] : [];
  });
}

const MOST = 1 << 20; // Of what was before, as much as a page wants to read.
/** Of what was said before, the newest parts that fit, each no longer than the page shows. */
export function newest(all) {
  let left = MOST;
  const from = all.findLastIndex((one) => {
    if (one.text) one.text = shorter(one.text);
    if (one.output) one.output = one.output.slice(0, SHOWN / 4);
    left -= JSON.stringify(one).length;
    return left < 0;
  });
  return all.slice(from + 1);
}

/** Everything the person has to see before they say yes: nothing of it is left out. */
export function call(input = {}, folder = "") {
  const { description, ...rest } = input;
  const take = (keys) => {
    const key = keys.find((one) => typeof rest[one] === "string");
    if (!key) return null;
    const value = rest[key];
    delete rest[key];
    return value;
  };
  const why = isText(description) ? description : "";
  const command = isText(rest.command);
  const main = take(MAIN);
  if (main === null) return { detail: JSON.stringify(rest, null, 2), before: null, change: null, more: "", why };
  const before = take(BEFORE), change = take(AFTER);
  // What is off is as if it were not there.
  const more = Object.entries(rest).filter(([, value]) => value !== false && value !== undefined)
    .map(([key, value]) => `${key}: ${JSON.stringify(value)}`).join(", ");
  return { detail: command ? main : named(main, folder), before, change, more, why };
}

/**
 * `before()` gives what was said before this began, the oldest first. `prompt(text, waits, id, now)`
 * gives the agent the person's words: after its turn when it `waits`, or `now`, into that turn.
 * `stop()` ends the turn, and `status(text)` is what the terminal says of remote control, or nothing
 * when it is off.
 */
export function attach({ neosian, agent, session, folder, working = false, before, prompt, stop, status = () => {} }) {
  const asks = new Map(); // What the agent asks now, and how to answer it.
  let later = []; // The page's prompts that the agent has not begun.
  let child, timer, pace, tries = 0, over = false;
  let model = "", step = "", words = "";

  let held; // What is told while the agent still looks for what was before, which comes first.

  const tell = (event) => {
    if (held) held.push(event);
    else child?.stdin.write(JSON.stringify(event) + "\n");
  };
  const begin = async (mine) => {
    const late = new Promise((resolve) => { setTimeout(resolve, PATIENCE).unref?.(); });
    const all = await Promise.race([Promise.resolve().then(before), late]).catch(() => undefined);
    if (child !== mine) return;
    const rest = held;
    held = undefined;
    if (all?.length) tell({ kind: "before", all: newest(all) });
    rest.forEach(tell);
  };
  const flush = () => {
    clearTimeout(pace);
    pace = undefined;
    if (words) tell({ kind: "text", step, add: words });
    words = "";
  };

  /** One question is over. The agent says whose answer came first. */
  const settle = (id, by, allow = null, given = null) => {
    if (asks.delete(id)) tell({ kind: "answered", id, by, allow, answers: given && Object.values(given).map(String) });
  };

  const answer = async (told) => {
    const ask = asks.get(told.id);
    if (!ask || ask.replied) return;
    ask.replied = true; // Now the agent's own word decides, not what it reports of it.
    const allow = told.allow === true;
    const given = allow && told.answers && typeof told.answers === "object" ? told.answers : null;
    try {
      await ask.reply({ allow, answers: given, message: told.message });
      settle(told.id, "remote", allow, given);
    } catch {
      settle(told.id, "elsewhere"); // Too late, or it was not taken: then the terminal has it.
    }
  };

  const direct = async ({ id, text, now }) => {
    const waits = working || later.length > 0;
    later.push({ id, text });
    tell({ kind: "said", id, text, from: "remote", later: waits });
    try {
      await prompt(text, waits, id, now === true);
    } catch (why) {
      later = later.filter((one) => one.id !== id);
      tell({ kind: "refused", id, why: String(why?.message ?? why) });
    }
  };

  // Answers whether a process that ends after this may be started again.
  const hear = (line) => {
    let told;
    try { told = JSON.parse(line); } catch { return true; }
    if (told.event === "stopped") return false; // Something only the person can change.
    if ("status" in told) status(told.status ?? undefined); // None while it is off.
    if (told.do === "prompt") void direct(told);
    if (told.do === "answer") void answer(told);
    if (told.do === "stop" && working) Promise.resolve().then(stop).catch(() => {});
    return true;
  };

  const start = () => {
    const began = Date.now();
    let rest = "", again = true;
    const mine = spawn(neosian, ["remote", "attach", "--agent", agent, "--session", session, "--folder", folder],
      { cwd: folder, stdio: ["pipe", "pipe", "ignore"] });
    child = mine;
    mine.stdin.on("error", () => {});
    held = before && [];
    if (before) void begin(mine);
    // What the page has to know of the session as it stands.
    if (model) tell({ kind: "model", model });
    if (working) tell({ kind: "start", begun: null });
    for (const [id, ask] of asks) if (!ask.replied) tell({ ...ask.about, id });
    mine.stdout.setEncoding("utf8");
    mine.stdout.on("data", (text) => {
      const lines = (rest + text).split("\n");
      rest = lines.pop() ?? "";
      if (rest.length > LONGEST) rest = "";
      for (const line of lines) if (child === mine && !hear(line)) again = false;
    });
    mine.on("error", () => { again = false; }); // One that cannot start is not tried again.
    mine.on("close", () => {
      if (over || child !== mine) return;
      child = undefined;
      held = undefined;
      later = [];
      status(undefined);
      if (Date.now() - began > AGAIN) tries = 0;
      if (!again || tries >= TRIES) return;
      tries += 1;
      timer = setTimeout(start, tries === 1 ? SOON : AGAIN);
      timer.unref?.();
    });
  };

  const one = {
    /** Whether the page sent exactly this, and the agent has not begun it. */
    waits: (text) => later.some((sent) => sent.text.trim() === text.trim()),
    /** The agent read this. What the page sent stands there already, and begins now. */
    said(text, { from = "terminal", id } = {}) {
      const place = later.findIndex((sent) => (id ? sent.id === id : sent.text.trim() === text.trim()));
      if (place >= 0) tell({ kind: "start", begun: later.splice(place, 1)[0].id });
      else tell({ kind: "said", id: null, text: shorter(text), from, later: false });
    },
    begin() {
      if (!working) tell({ kind: "start", begun: null });
      working = true;
    },
    end({ stopped = false, failed } = {}) {
      flush();
      for (const [id, ask] of asks) if (!ask.replied) settle(id, "elsewhere");
      if (working) tell({ kind: "end", stopped, failed });
      working = false;
    },
    /** What a command showed that the agent never saw. */
    did(id, text = "") {
      one.said("", { id });
      if (text) tell({ kind: "text", step: randomUUID(), add: shorter(text) });
      if (!working) tell({ kind: "end", stopped: false });
    },
    model(name) {
      if (isText(name) && name !== model) tell({ kind: "model", model: name });
      if (isText(name)) model = name;
    },
    text(part, add) {
      if (part !== step) flush();
      step = part;
      words += add;
      pace ??= setTimeout(flush, PIECE);
    },
    tool(id, tool, about) {
      flush();
      tell({ kind: "tool", id, tool, detail: about });
    },
    done(id, ok, output = "", seen = []) {
      for (const data of seen) tell({ kind: "picture", of: id, data });
      tell({ kind: "done", id, ok, output: shorter(output) });
    },
    /** A question of the agent. `reply` fails when another answer came first. */
    ask(id, about, reply) {
      if (asks.has(id)) return;
      flush();
      const whole = { kind: "ask", detail: "", before: null, change: null, more: "", why: "", plan: false, questions: null, ...about };
      asks.set(id, { about: whole, reply, replied: false });
      tell({ ...whole, id });
    },
    /** The agent has an answer that did not come from here. */
    answered(id) { if (!asks.get(id)?.replied) settle(id, "elsewhere"); },
    /** What the page sent, or all of it that waits, will not be read any more. */
    dropped(id, why) {
      const gone = later.filter((sent) => id === "all" || sent.id === id);
      later = later.filter((sent) => !gone.includes(sent));
      for (const sent of gone) tell({ kind: "refused", id: sent.id, why });
    },
    close() {
      flush();
      over = true;
      clearTimeout(timer);
      asks.clear();
      status(undefined);
      child?.stdin.end();
      child = undefined;
    },
  };
  start();
  return one;
}
