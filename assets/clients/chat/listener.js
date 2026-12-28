// One session listening for chat messages, for the agents whose extensions run
// in Node or Bun. The process and its connection belong to `neosian chat
// wait`; the turn belongs to the agent. A notice says who wrote and where. The
// message itself is read by the agent through neosian's tool, which marks it as
// someone else's words.
import { spawn } from "node:child_process";

const AGAIN = 60000; // A listener that ended by accident is started once more after this.
const TRIES = 5;
const LONGEST = 65536;

const event = (line) => {
  try {
    const value = JSON.parse(line);
    return value && typeof value.event === "string" ? value : null;
  } catch { return null; }
};

// `idle()` says whether a turn may start now, `submit(text)` starts one with the
// notice, and `note(text)` shows the person a line that costs no turn.
export function listen({ neosian, agent, session, directory, idle, submit, note }) {
  const waiting = new Map(); // One notice for each chat, kept while a turn runs.
  let child, timer, tries = 0, over = false;

  const deliver = async () => {
    if (over || waiting.size === 0 || !idle()) return;
    const told = [...waiting];
    waiting.clear();
    try {
      await submit(told.map(([, notice]) => notice).join("\n\n"));
    } catch {
      // Not taken: kept for the end of the next turn, unless a newer one came.
      for (const [chat, notice] of told) if (!waiting.has(chat)) waiting.set(chat, notice);
    }
  };

  // Answers whether a listener that ends after this may be started again.
  const hear = (told) => {
    if (told.event === "ready") {
      tries = 0;
      one.identity = typeof told.session === "string" ? told.session : "";
    } else if (told.event === "message" && typeof told.notice === "string") {
      if (told.wake === true) {
        waiting.set(told.chat, told.notice);
        void deliver();
      } else {
        note(typeof told.name === "string" ? `New neosian message from ${told.name}` : "New neosian message");
      }
    }
    return told.event !== "stopped"; // Something only a person can change.
  };

  // A word for what the session does, or an empty line when it is used.
  const tell = (text) => { child?.stdin.write(text + "\n"); };

  const start = () => {
    let rest = "", again = true;
    const mine = spawn(neosian, ["chat", "wait", "--attached", "--agent", agent, "--session", session],
      { cwd: directory, stdio: ["pipe", "pipe", "ignore"] });
    child = mine;
    mine.stdin.on("error", () => {});
    tell(idle() ? "idle" : "working");
    mine.stdout.setEncoding("utf8");
    mine.stdout.on("data", (text) => {
      const lines = (rest + text).split("\n");
      rest = lines.pop() ?? "";
      if (rest.length > LONGEST) rest = "";
      for (const line of lines) {
        const told = event(line);
        if (told && !over && !hear(told)) again = false;
      }
    });
    mine.on("error", () => { again = false; }); // One that cannot start is not tried again.
    mine.on("close", () => {
      if (over || child !== mine) return;
      child = undefined;
      if (!again || tries >= TRIES) return;
      tries += 1;
      timer = setTimeout(start, AGAIN);
      timer.unref?.();
    });
  };

  const one = {
    identity: "", // What neosian calls this session, from the listener.
    // A turn begins. The host sends a new chat to the session used last.
    used() { tell(""); tell("working"); },
    // A turn is over.
    settled() { tell("idle"); void deliver(); },
    // What a chat's notice is now; `read` drops it only when it is still that.
    notice(chat) { return waiting.get(chat); },
    read(chat, told) { if (waiting.get(chat) === told) waiting.delete(chat); },
    end() {
      over = true;
      clearTimeout(timer);
      waiting.clear();
      child?.stdin.end();
      child = undefined;
    },
  };
  start();
  return one;
}
