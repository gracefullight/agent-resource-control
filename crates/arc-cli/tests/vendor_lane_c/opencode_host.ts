// Fixture host for Lane C (not a vendor): loads generated OpenCode plugins
// in plugin order and calls their shell hooks with the signature
// opencode.ai/v2/docs/build/plugins/server documents:
// `ctx.shell.hook("create.before", (event) => ...)` with
// `ShellCreateBefore { command, cwd, timeout, shell, env }`; later hooks see
// earlier hooks' changes.
//
// argv: <request.json> <plugin>...; the request is
// `{ cwd, deliveries: [{ event, redeliveries }] }`. A delivery runs every
// hook on one event object; each redelivery runs them again on that same
// object from its original command. Prints `{ hooks, results: [[event,
// ...]] }`, one snapshot per run.
import { readFileSync } from "node:fs";

const [requestPath, ...plugins] = process.argv.slice(2);
const request = JSON.parse(readFileSync(requestPath, "utf8"));
const hooks = [];
const ctx = {
  location: { directory: request.cwd, project: { canonical: request.cwd } },
  storage: { async set() {}, async get() {} },
  shell: {
    async hook(name, callback) {
      if (name === "create.before") hooks.push(callback);
      return { dispose() {} };
    },
  },
};
for (const plugin of plugins) {
  const definition = (await import(plugin)).default;
  await definition.setup(ctx);
}
const results = [];
for (const delivery of request.deliveries) {
  const event = structuredClone(delivery.event);
  const original = event.command;
  const runs = [];
  for (let run = 0; run <= (delivery.redeliveries ?? 0); run++) {
    event.command = original;
    for (const hook of hooks) await hook(event);
    runs.push(structuredClone(event));
  }
  results.push(runs);
}
process.stdout.write(JSON.stringify({ hooks: hooks.length, results }));
