// neosian chat notices for OpenCode 2, written by `neosian setup` and `neosian
// chat connect`; run one of them again rather than editing. It runs in
// OpenCode's window: every session open there listens, and none does once the
// window is closed.
import { listen } from "./listener.js";

const NEOSIAN = __NEOSIAN__;
const MOST = 8; // Open tabs that listen; each one holds a connection.
const LOOK = 1000;

export default {
  id: "neosian-chat",
  setup(context) {
    const { client, data, ui } = context;
    const listening = new Map();
    const reads = new Map(); // Tool calls that read a chat, with its notice then.
    let last = "";

    // A subagent's session is shown in place of the one that started it.
    const root = (id) => data.session.root(id) ?? id;
    const open = () => {
      const now = ui.router.current();
      if (now?.type === "session") last = root(now.sessionID);
      const tabs = ui.tabs.enabled() ? ui.tabs.list().map((tab) => tab.sessionID) : [];
      return new Set([last, ...tabs].filter(Boolean).slice(0, MOST));
    };
    const start = (id) => listen({
      neosian: NEOSIAN,
      agent: "opencode",
      session: id,
      directory: (data.session.get(id)?.location ?? context.location ?? data.location.default())?.directory,
      idle: () => data.session.status(id) !== "running",
      submit: (text) => client.session.synthetic({
        sessionID: id, text, description: "neosian message", delivery: "queue" }),
      note: (message) => ui.toast.show({ message }),
    });
    const look = () => {
      const now = open();
      for (const [id, one] of listening) if (!now.has(id)) { one.end(); listening.delete(id); }
      for (const id of now) if (!listening.has(id)) listening.set(id, start(id));
    };

    // A read of a chat's latest shows the agent what the notice was about,
    // unless it failed or another message arrived meanwhile.
    const reading = (one, call, input) => {
      const { command, chat, before } = input ?? {};
      const told = one.notice(chat);
      if (command === "read" && !before && told && !reads.has(call)) reads.set(call, { chat, told });
    };
    const over = (one, call, well) => {
      const read = reads.get(call);
      reads.delete(call);
      if (read && well) one.read(read.chat, read.told);
    };
    // OpenCode's `execute` runs connected tools as calls within its own.
    const within = (one, { id, metadata }) => {
      for (const [at, call] of (metadata?.toolCalls ?? []).entries()) {
        if (call.status === "running") reading(one, `${id}/${at}`, call.input);
        else over(one, `${id}/${at}`, call.status === "completed");
      }
    };

    const stop = data.listen(({ details }) => {
      const { type, data: about } = details;
      const one = listening.get(about?.sessionID);
      if (!one) return;
      if (type === "session.execution.started") one.used();
      else if (type.startsWith("session.execution.")) one.settled();
      else if (type === "session.tool.called") reading(one, about.id, about.input);
      else if (type === "session.tool.progress") within(one, about);
      else if (type === "session.tool.success" || type === "session.tool.failed") {
        within(one, about);
        over(one, about.id, type === "session.tool.success");
      } else if (type === "session.deleted") {
        one.end();
        listening.delete(about.sessionID);
        if (last === about.sessionID) last = "";
      }
    });
    look();
    const timer = setInterval(look, LOOK);
    return () => {
      clearInterval(timer);
      stop();
      for (const one of listening.values()) one.end();
      listening.clear();
    };
  },
};
