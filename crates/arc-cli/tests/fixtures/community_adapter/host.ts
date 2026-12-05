// Acme Host fixture (not a vendor): a host outside the 11 official vendors.
// It discovers community adapters installed at
// ~/.acme/extensions/<id>/src/adapter.ts (the host's documented layout).
// Modes (argv after the script):
//   install <package-dir>  reads the package's exported ADAPTER_ID and copies
//                          <package-dir>/adapter.ts to that layout;
//   uninstall <id>         removes ~/.acme/extensions/<id> and nothing else;
//   call <call.json>       delivers one bash tool call to each installed
//                          adapter in name order and stops at the first
//                          non-allow decision. When the request says `run`,
//                          it runs the call once through /bin/sh in the
//                          call's cwd: the replacement a `replace` decision
//                          names, else the original command; a `block`
//                          decision runs nothing. Prints
//                          { adapters, decision, outcome, ran }, where
//                          outcome is the deciding adapter's lastOutcome
//                          (null with no adapter) and ran is null or
//                          { stdout, stderr, status }.
// call = { command, cwd, sessionId, toolCallId, run }.
import { spawnSync } from "node:child_process";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  rmSync,
} from "node:fs";
import { pathToFileURL } from "node:url";

const [mode, arg] = process.argv.slice(2);
const dir = `${process.env.HOME}/.acme/extensions`;
const ID = /^[a-z0-9][a-z0-9-]*$/;

if (mode === "install") {
  const { ADAPTER_ID: id } = await import(pathToFileURL(`${arg}/adapter.ts`).href);
  if (typeof id !== "string" || !ID.test(id)) throw new Error(`bad adapter id: ${id}`);
  if (existsSync(`${dir}/${id}`)) throw new Error(`${id} is already installed`);
  mkdirSync(`${dir}/${id}/src`, { recursive: true });
  copyFileSync(`${arg}/adapter.ts`, `${dir}/${id}/src/adapter.ts`);
  process.stdout.write(`installed ${id}\n`);
  process.exit(0);
}
if (mode === "uninstall") {
  if (!ID.test(arg ?? "") || !existsSync(`${dir}/${arg}`)) {
    throw new Error(`${arg} is not installed`);
  }
  rmSync(`${dir}/${arg}`, { recursive: true });
  process.stdout.write(`uninstalled ${arg}\n`);
  process.exit(0);
}
if (mode !== "call") throw new Error(`unknown mode: ${mode}`);

const call = JSON.parse(readFileSync(arg, "utf8"));
const adapters = [];
if (existsSync(dir)) {
  for (const entry of readdirSync(dir).sort()) {
    const file = `${dir}/${entry}/src/adapter.ts`;
    if (existsSync(file)) adapters.push(await import(pathToFileURL(file).href));
  }
}
let decision = { kind: "allow" };
let outcome = null;
for (const adapter of adapters) {
  decision = await adapter.preExecute(call);
  outcome = adapter.lastOutcome ?? null;
  if (decision.kind !== "allow") break;
}
let ran = null;
if (call.run && decision.kind !== "block") {
  const command = decision.kind === "replace" ? decision.replacement : call.command;
  const result = spawnSync("/bin/sh", ["-c", command], {
    cwd: call.cwd,
    env: process.env,
    encoding: "utf8",
  });
  ran = { stdout: result.stdout, stderr: result.stderr, status: result.status };
}
process.stdout.write(`${JSON.stringify({ adapters: adapters.length, decision, outcome, ran })}\n`);