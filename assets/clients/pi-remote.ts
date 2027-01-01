// neosian remote control for Pi, written by `neosian remote on` and taken out by
// `neosian remote off`. The person can direct the session that is open in the
// terminal from their host's page too, until Pi leaves it. Pi asks nobody before
// it acts, so nobody is asked on the page either.
import type { ExtensionAPI, ExtensionContext } from "@earendil-works/pi-coding-agent";
// @ts-ignore: plain JavaScript beside this file
import { attach, detail, pictures, shorter } from "./attached.js";

const NEOSIAN = __NEOSIAN__;
const COMMAND = /^\/([^\s/]+)(?:\s|$)/; // Not a path.
// Pi's own commands are not among those it lists. Most open a panel.
const OWN = ["settings", "model", "scoped-models", "export", "import", "share", "copy", "name", "session", "changelog",
  "hotkeys", "fork", "clone", "tree", "thinking", "trust", "login", "logout", "new", "resume", "reload", "bug", "quit"];

const textOf = (content: unknown): string =>
  typeof content === "string" ? content
    : Array.isArray(content) ? content.map((one) => (typeof one?.text === "string" ? one.text : "")).join("") : "";

/** What was said before, on the branch that the terminal shows. */
function before(ctx: ExtensionContext) {
  const all: Record<string, unknown>[] = [];
  const steps = new Map<string, Record<string, unknown>>();
  for (const entry of ctx.sessionManager.getBranch()) {
    if (entry.type !== "message") continue;
    const at = entry.timestamp;
    const read = entry.message as { role: string; content?: unknown; toolCallId?: string; isError?: boolean };
    const text = textOf(read.content);
    if (read.role === "toolResult") {
      Object.assign(steps.get(read.toolCallId ?? "") ?? {}, { output: text, ok: !read.isError });
      continue;
    }
    if (read.role !== "user" && read.role !== "assistant") continue;
    if (text) all.push({ at, from: read.role === "user" ? "terminal" : "agent", text });
    for (const one of Array.isArray(read.content) ? read.content : []) {
      if (one?.type !== "toolCall") continue;
      const step = { at, tool: one.name, detail: detail(one.arguments, ctx.cwd), output: "", ok: true };
      steps.set(one.id, step);
      all.push(step);
    }
  }
  return all;
}

export default function neosianRemote(pi: ExtensionAPI) {
  let one: ReturnType<typeof attach> | undefined;
  let commands: string[] = []; // The page's, whose words reach the session as another text.
  let typed: string[] = [];
  let message = 0;
  let last: { stopReason?: string; errorMessage?: string } = {};

  const prompt = (ctx: ExtensionContext, text: string, waits: boolean, id: string, now: boolean) => {
    const [, name] = COMMAND.exec(text) ?? [];
    const how = waits ? { deliverAs: now ? "steer" as const : "followUp" as const } : {};
    if (!name) { pi.sendUserMessage(text, how); return; }
    if (name === "compact") {
      ctx.compact({ customInstructions: text.slice(8).trim() || undefined });
      one?.did(id);
      return;
    }
    const known = pi.getCommands().find((command) => command.name === name);
    if (!known) throw new Error(OWN.includes(name) ? "terminal" : "unknown");
    if (known.source === "extension") one?.did(id); // It does its work without the agent.
    else commands.push(id);
    pi.sendUserMessage(text, { ...how, expandPromptTemplates: true });
  };

  pi.on("session_start", (_event, ctx: ExtensionContext) => {
    one?.close();
    one = undefined;
    commands = [];
    typed = [];
    if (ctx.mode !== "tui") return; // One that answers and ends is not open.
    one = attach({
      neosian: NEOSIAN,
      agent: "pi",
      session: ctx.sessionManager.getSessionId(),
      folder: ctx.cwd,
      working: !ctx.isIdle(),
      before: () => before(ctx),
      prompt: (text: string, waits: boolean, id: string, now: boolean) => prompt(ctx, text, waits, id, now),
      stop: () => ctx.abort(),
      status: (text?: string) => ctx.ui.setStatus("neosian-remote", text ? `neosian: ${text}` : undefined),
    });
    one.model(ctx.model?.id);
  });
  pi.on("model_select", (event) => { one?.model(event.model?.id); });
  pi.on("input", (event) => { if (event.source === "interactive") typed.push(event.text); });
  pi.on("agent_start", (_event, ctx) => {
    one?.begin();
    one?.model(ctx.model?.id);
  });
  pi.on("agent_settled", (_event, ctx) => {
    typed = [];
    // Pi gives what waited back to the person at the terminal when it is stopped.
    if (last.stopReason === "aborted" && !ctx.hasPendingMessages()) {
      one?.dropped("all", "back");
      commands = [];
    }
    one?.end({ stopped: last.stopReason === "aborted", failed: last.stopReason === "error" ? last.errorMessage ?? "error" : undefined });
    last = {};
  });

  pi.on("message_start", ({ message: read }) => {
    message += 1;
    const text = textOf((read as { content?: unknown }).content);
    if (read.role === "custom") {
      if ((read as { display?: boolean }).display !== false) one?.said(text, { from: "other" });
      return;
    }
    if (read.role !== "user") return;
    const place = typed.indexOf(text);
    if (place >= 0) typed.splice(place, 1);
    // Neither typed nor sent like this: a command of the page, in its own words.
    const id = place < 0 && !one?.waits(text) ? commands.shift() : undefined;
    one?.said(text, { id });
  });
  pi.on("message_update", ({ assistantMessageEvent: piece }) => {
    if (piece.type === "text_delta") one?.text(`${message}:${piece.contentIndex}`, piece.delta);
  });
  pi.on("message_end", ({ message: read }) => {
    if (read.role === "assistant") last = read as typeof last;
  });
  pi.on("tool_execution_start", (event, ctx) => { one?.tool(event.toolCallId, event.toolName, detail(event.args, ctx.cwd)); });
  pi.on("tool_execution_end", (event) => {
    const content = event.result?.content;
    one?.done(event.toolCallId, !event.isError, shorter(textOf(content)), pictures(content));
  });
  pi.on("session_shutdown", () => {
    one?.close();
    one = undefined;
  });
}
