// Fixture host for Lane C (not a vendor): loads generated Pi extensions in
// the given order and calls their `tool_call` handlers with the signature
// docs.pi.dev/latest/extensions documents: `pi.on("tool_call", async (event,
// ctx) => ...)`, event `{ toolName, toolCallId, input }` with a mutable
// `input`, and `ctx.cwd` / `ctx.sessionManager.getSessionId()`.
//
// argv: <request.json> <extension>...; the request is
// `{ cwd, session, deliveries: [{ toolName, toolCallId, input }] }`. Each
// delivery is a fresh event object (a redelivery repeats its ids). Prints
// `{ handlers, results: [{ blocked, input }] }`.
import { readFileSync } from "node:fs";

const [requestPath, ...extensions] = process.argv.slice(2);
const request = JSON.parse(readFileSync(requestPath, "utf8"));
const handlers = [];
const pi = {
  on(name, handler) {
    if (name === "tool_call") handlers.push(handler);
  },
};
for (const extension of extensions) {
  const factory = (await import(extension)).default;
  await factory(pi);
}
const ctx = {
  cwd: request.cwd,
  hasUI: false,
  sessionManager: {
    getCwd: () => request.cwd,
    getSessionId: () => request.session,
  },
};
const results = [];
for (const delivery of request.deliveries) {
  const event = {
    type: "tool_call",
    toolName: delivery.toolName,
    toolCallId: delivery.toolCallId,
    input: structuredClone(delivery.input),
  };
  let blocked = null;
  for (const handler of handlers) {
    const result = await handler(event, ctx);
    if (result?.block) blocked = result;
  }
  results.push({ blocked, input: event.input });
}
process.stdout.write(JSON.stringify({ handlers: handlers.length, results }));
