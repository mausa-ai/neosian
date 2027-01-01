// neosian remote control for OpenCode 2, written by `neosian remote on` and
// taken out by `neosian remote off`. It runs in OpenCode's window: the person can
// direct every session open there from their host's page too, and none once the
// window is closed.
import { TextRenderable } from "@opentui/core";
import { attach, call, detail, pictures } from "./attached.js";

const NEOSIAN = __NEOSIAN__;
const MOST = 8; // Open tabs that are attached; each one holds a connection.
const LOOK = 1000;
const COMMAND = /^\/([^\s/]+)(?:\s+([^]*))?$/; // Not a path.

export default {
  id: "neosian-remote",
  setup(context) {
    const { client, data, keymap, ui } = context;
    const attached = new Map(); // By session: what is attached, and what the terminal says of it.
    const inbox = new Map(); // What waits to be read, by its ID there.
    const calls = new Map(); // The calls of a turn, by ID.
    const lines = new Set(); // Where the terminal shows the status.
    let last = "";

    // A subagent's session is shown in place of the one that started it.
    const root = (id) => data.session.root(id) ?? id;
    const shown = () => {
      const now = ui.router.current();
      return now?.type === "session" ? root(now.sessionID) : "";
    };
    const open = () => {
      last = shown() || last;
      const tabs = ui.tabs.enabled() ? ui.tabs.list().map((tab) => root(tab.sessionID)) : [];
      return new Set([last, ...tabs].filter(Boolean).slice(0, MOST));
    };
    const say = () => {
      const text = attached.get(shown())?.status ?? "";
      for (const line of lines) {
        if (line.isDestroyed) { lines.delete(line); continue; }
        line.content = text;
        line.visible = text !== "";
      }
    };
    const folderOf = (id) => (data.session.get(id)?.location ?? context.location ?? data.location.default())?.directory;

    /** What begins with a slash is a command, as it is at the terminal. */
    const command = async (at, id, name, text) => {
      const { data: known } = await client.command.list({ location: { directory: at.folder } });
      if (known.some((one) => one.name === name)) {
        at.commands.push(id); // Its words reach the session as another text.
        try {
          await client.session.command({ sessionID: at.session, name, text });
        } catch (why) {
          at.commands = at.commands.filter((one) => one !== id);
          throw why;
        }
      } else if (name === "compact") {
        await client.session.compact({ sessionID: at.session });
        at.one.did(id);
      } else {
        const own = keymap.commands().flatMap(({ slash }) => (slash ? [slash.name, ...(slash.aliases ?? [])] : []));
        throw new Error(own.includes(name) ? "terminal" : "unknown");
      }
    };

    const start = (session) => {
      const folder = folderOf(session);
      if (!folder) return; // Not loaded yet; the next look finds it.
      const at = { session, folder, status: "", commands: [], sent: new Map() };
      attached.set(session, at);
      at.one = attach({
        neosian: NEOSIAN, agent: "opencode", session, folder,
        working: data.session.status(session) === "running",
        before: () => before(at),
        prompt: async (text, _waits, id, now) => {
          const [, name, args = ""] = COMMAND.exec(text) ?? [];
          if (name) return command(at, id, name, args);
          const { id: place } = await client.session.prompt({ sessionID: session, text, delivery: now ? "steer" : "queue" });
          at.sent.set(place, id);
        },
        stop: () => client.session.interrupt({ sessionID: session }),
        status: (text) => { at.status = text ? `neosian: ${text}` : ""; say(); },
      });
      void waiting(at);
    };

    /** What was said before, as OpenCode keeps it: the newest come first. */
    const before = async ({ session, folder }) => {
      const { data: read } = await client.message.list({ sessionID: session, limit: 200, order: "desc" });
      return read.toReversed().flatMap(({ type, time, text, content = [] }) => {
        const at = time?.created ? new Date(time.created).toISOString() : undefined;
        if (type === "user") return text ? [{ at, from: "terminal", text }] : [];
        if (type === "synthetic") return text ? [{ at, from: "other", text }] : [];
        if (type !== "assistant") return [];
        return content.flatMap((part) => {
          if (part.type === "text") return part.text ? [{ at, from: "agent", text: part.text }] : [];
          if (part.type !== "tool") return [];
          const { status, input, content: gave, error } = part.state ?? {};
          const about = detail(typeof input === "object" && input ? input : {}, folder);
          return [{ at, tool: part.name, detail: about, output: error?.message ?? written(gave), ok: status !== "error" }];
        });
      });
    };

    /** What was asked before the page could be told of it. */
    const waiting = async (at) => {
      const sessionID = at.session;
      const [asked, forms] = await Promise.all([client.permission.list({ sessionID }), client.session.form.list({ sessionID })]
        .map((list) => list.then((found) => found.data ?? found, () => [])));
      if (attached.get(sessionID) !== at) return;
      for (const one of asked) permission(at, one);
      for (const one of forms) question(at, one);
    };

    const permission = (at, { id, sessionID, action, resources = [], source }) => {
      const input = calls.get(source?.id)?.input;
      const known = input ? call(input, at.folder) : { detail: resources.join("\n") };
      // What the rule is about, when the call alone does not say it.
      const beside = resources.filter((one) => one !== known.detail);
      const more = [known.more, input && beside.length ? `${action}: ${beside.join(", ")}` : ""].filter(Boolean).join(", ");
      at.one.ask(id, { ...known, tool: action, more }, ({ allow, message }) =>
        // Without a message OpenCode ends the whole turn on a no.
        client.permission.reply({ sessionID, requestID: id, ...(allow ? { decision: "once" } : { decision: "reject", message }) }));
    };

    const question = (at, { id, sessionID, title, fields = [] }) => {
      const asked = fields.filter(({ hidden }) => !hidden);
      const questions = asked.map((field) => ({
        question: field.description ?? field.title ?? title ?? field.key,
        options: (field.options ?? []).map(({ label, value, description }) => ({ label: label ?? String(value), description })),
        multiSelect: field.type === "multiselect",
      }));
      const given = (field, said) => {
        const options = field.options ?? [];
        const of = (text) => options.find(({ label, value }) => (label ?? String(value)) === text)?.value;
        if (field.type === "multiselect") return said.split(", ").map((text) => of(text) ?? text);
        if (field.type === "boolean") return of(said) ?? /^(yes|true)$/i.test(said);
        if (field.type === "number" || field.type === "integer") return of(said) ?? Number(said);
        return of(said) ?? said;
      };
      at.one.ask(id, { tool: "question", questions }, ({ allow, answers }) => {
        if (!allow || !answers) return client.session.form.cancel({ sessionID, formID: id });
        const said = asked.map((field, place) => [field, answers[questions[place].question]]).filter(([, text]) => typeof text === "string");
        return client.session.form.reply({ sessionID, formID: id, answer: Object.fromEntries(said.map(([field, text]) => [field.key, given(field, text)])) });
      });
    };

    /** The agent reads what waited: the page's prompt, the terminal's, or another program's. */
    const read = (at, id) => {
      const item = inbox.get(id);
      inbox.delete(id);
      const mine = at.sent.get(id) ?? (item?.type === "user" && item.command);
      at.sent.delete(id);
      const text = item?.payload?.text ?? "";
      if (mine) at.one.said(text, { id: mine });
      else if (item) at.one.said(text, { from: item.type === "user" ? "terminal" : "other" });
    };

    const written = (content = []) => content.map(({ text }) => text ?? "").join("\n");
    const own = {
      "session.inbox.enqueued": (at, { inboxID, item }) => {
        const command = item.type === "user" && !at.sent.has(inboxID) && item.delivery !== "queue" ? at.commands.shift() : undefined;
        inbox.set(inboxID, { ...item, command });
      },
      "session.inbox.delivered": (at, { inboxID }) => read(at, inboxID),
      "session.inbox.cancelled": (at, { inboxID }) => {
        inbox.delete(inboxID);
        at.one.dropped(at.sent.get(inboxID), "dropped");
      },
      "session.execution.started": (at) => at.one.begin(),
      "session.execution.succeeded": (at) => at.one.end(),
      "session.execution.interrupted": (at) => at.one.end({ stopped: true }),
      "session.execution.failed": (at, { error }) => at.one.end({ failed: error?.message ?? "error" }),
      "session.step.started": (at, { model }) => at.one.model(model?.id),
      "session.text.delta": (at, about) => at.one.text(`${about.assistantMessageID}:${about.ordinal}`, about.delta),
      "session.tool.called": (at, { id, input }) => at.one.tool(id, calls.get(id)?.name ?? "tool", detail(input, at.folder)),
      "session.tool.success": (at, { id, content }) => at.one.done(id, true, written(content), pictures(content)),
      "session.tool.failed": (at, { id, error }) => at.one.done(id, false, error?.message),
      "session.deleted": (at) => { at.one.close(); attached.delete(at.session); if (last === at.session) last = ""; },
    };
    // A subagent's steps are not shown; what it asks the person is.
    const anyone = {
      "session.tool.input.started": (_at, { id, name }) => { calls.set(id, { name }); },
      "session.tool.called": (_at, { id, input }) => { calls.set(id, { name: "tool", ...calls.get(id), input }); },
      "session.tool.success": (_at, { id }) => { calls.delete(id); },
      "session.tool.failed": (_at, { id }) => { calls.delete(id); },
      "permission.asked": permission,
      "permission.replied": (at, { requestID }) => at.one.answered(requestID),
      "form.created": (at, { form }) => question(at, form),
      "form.replied": (at, { id }) => at.one.answered(id),
      "form.cancelled": (at, { id }) => at.one.answered(id),
    };

    const stop = data.listen(({ details: { type, data: about } }) => {
      const id = about?.sessionID ?? about?.form?.sessionID;
      const at = id && attached.get(root(id));
      if (!at) return;
      anyone[type]?.(at, about);
      if (at.session === id) own[type]?.(at, about);
    });
    const look = () => {
      const now = open();
      for (const [id, { one }] of attached) if (!now.has(id)) { one.close(); attached.delete(id); }
      for (const id of now) if (!attached.has(id)) start(id);
      say();
    };
    ui.slot({ append: "session.composer.top", render: () => {
      const line = new TextRenderable(context.renderer, { content: "", visible: false });
      lines.add(line);
      queueMicrotask(say);
      return line;
    } });
    look();
    const timer = setInterval(look, LOOK);
    return () => {
      clearInterval(timer);
      stop();
      for (const { one } of attached.values()) one.close();
      attached.clear();
    };
  },
};
