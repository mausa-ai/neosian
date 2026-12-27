// neosian chat notices for Pi, written by `neosian setup` and `neosian chat
// connect`; run one of them again rather than editing. The session that is open
// in the terminal listens, and stops when Pi leaves it.
import type { ExtensionAPI, ExtensionContext } from "@earendil-works/pi-coding-agent";
// @ts-ignore: plain JavaScript beside this file
import { listen } from "./listener.js";

const NEOSIAN = __NEOSIAN__;
const TOOL = /^mcp__neosian[\w-]*__chat$/; // An older registration has another server name.

export default function neosianChat(pi: ExtensionAPI) {
  let one: ReturnType<typeof listen> | undefined;
  const reads = new Map<string, { chat: string; told: string }>();

  pi.on("session_start", (_event, ctx: ExtensionContext) => {
    one?.end();
    one = undefined;
    reads.clear();
    if (ctx.mode !== "tui") return; // One that answers and ends has nobody to tell.
    one = listen({
      neosian: NEOSIAN,
      agent: "pi",
      session: ctx.sessionManager.getSessionId(),
      directory: ctx.cwd,
      idle: () => ctx.isIdle(),
      submit: (content: string) => pi.sendMessage(
        { customType: "neosian-chat", content, display: true },
        { triggerTurn: true, deliverAs: "followUp" }),
      note: (message: string) => ctx.ui.notify(message, "info"),
    });
  });
  pi.on("agent_start", () => { one?.used(); });
  pi.on("agent_settled", () => { one?.settled(); });
  // Answers come back to the session a message names, so it is always the one
  // that listens here, also when the agent knows itself by another ID.
  pi.on("tool_call", (event) => {
    if (!one || !TOOL.test(event.toolName)) return;
    const input = event.input as { command?: string; chat?: string; before?: number; session?: string };
    if (one.identity) input.session = one.identity;
    const told = input.chat && one.notice(input.chat);
    if (input.command === "read" && !input.before && told) reads.set(event.toolCallId, { chat: input.chat!, told });
  });
  // A read of the chat's latest showed what the notice was about, unless it
  // failed or another message arrived meanwhile.
  pi.on("tool_result", (event) => {
    const read = reads.get(event.toolCallId);
    reads.delete(event.toolCallId);
    if (read && !event.isError) one?.read(read.chat, read.told);
  });
  pi.on("session_shutdown", () => {
    one?.end();
    one = undefined;
  });
}
