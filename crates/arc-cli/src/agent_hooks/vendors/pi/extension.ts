// Pi extension API (docs.pi.dev/latest/extensions): a default factory that
// receives ExtensionAPI; `tool_call` fires before a tool runs, and
// `event.input` is mutable in place.
export default function (pi) {
  pi.on("tool_call", async (event, ctx) => {
    if (event?.toolName !== "bash" || typeof event?.input?.command !== "string") {
      return undefined;
    }
    const cwd = arcCwd(ctx?.cwd);
    let session;
    try {
      session = ctx?.sessionManager?.getSessionId?.();
    } catch {}
    const answer = await arcAsk(
      {
        hook_event_name: "tool_call",
        tool_name: "bash",
        session_id: typeof session === "string" ? session : undefined,
        tool_use_id: typeof event.toolCallId === "string" ? event.toolCallId : undefined,
        cwd,
        tool_input: { command: event.input.command },
      },
      cwd,
    );
    if (typeof answer?.command === "string") {
      event.input.command = answer.command;
    }
    return undefined;
  });
}
