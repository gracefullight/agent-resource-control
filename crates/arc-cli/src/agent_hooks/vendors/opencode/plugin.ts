// OpenCode server plugin (opencode.ai/v2/docs/build/plugins/server): the
// shell hook `create.before` may modify the shell command before execution.
// The event names no session or call, so ARC names one per plugin process
// and one per event object; every ARC plugin instance of this process
// shares them.
const ARC_STATE = (globalThis[Symbol.for("arc.opencode.shell")] ??= {
  session: crypto.randomUUID(),
  calls: new WeakMap(),
});

const arcDefine = await import("@opencode/plugin").then(
  (module) => module?.Plugin?.define ?? ((plugin) => plugin),
  () => (plugin) => plugin,
);

export default arcDefine({
  id: ARC_PLUGIN_ID,
  async setup(ctx) {
    await ctx.shell.hook("create.before", async (event) => {
      if (typeof event?.command !== "string") return;
      let call = ARC_STATE.calls.get(event);
      if (call === undefined) {
        call = crypto.randomUUID();
        ARC_STATE.calls.set(event, call);
      }
      const cwd = arcCwd(event.cwd);
      const answer = await arcAsk(
        {
          hook_event_name: "create.before",
          tool_name: "shell",
          session_id: ARC_STATE.session,
          tool_use_id: call,
          cwd,
          tool_input: { command: event.command },
        },
        cwd,
      );
      if (typeof answer?.command === "string") {
        event.command = answer.command;
      }
    });
  },
});
