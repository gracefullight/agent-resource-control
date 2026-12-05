// Lane B fixture host for the generated DeepSeek Harness plugin. It loads
// the plugin module as Cordis would (exports `name` and `apply(ctx)`),
// records the listener `apply` registers through `ctx.on`, and calls the
// documented `'tools/pre-execute'(exec, next)` waterfall listener once
// (docs/subsystems/tools.md) with only documented `ToolExecution` fields:
// `callId`, `rootCallId`, `token`, `name`, `arguments` and `signal`.
// `next()` is the default allow. Like the harness's tool body, an allowed
// `bash` call then runs its command once through /bin/sh; a denied call
// runs nothing. It prints the PreToolDecision, how often `next()` was
// called and the command's exit status (`null` when it did not run).
import { spawnSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { pathToFileURL } from 'node:url'

const [pluginPath, callPath] = process.argv.slice(2)
const call = JSON.parse(readFileSync(callPath, 'utf8'))
const listeners = new Map()
const ctx = {
  on(event, listener) {
    listeners.set(event, listener)
    return () => listeners.delete(event)
  },
}
const plugin = await import(pathToFileURL(pluginPath).href)
if (plugin.name !== 'arc-guard' || typeof plugin.apply !== 'function') {
  throw new Error(`not a Cordis plugin: ${pluginPath}`)
}
plugin.apply(ctx)
const listener = listeners.get('tools/pre-execute')
if (typeof listener !== 'function') throw new Error('no tools/pre-execute listener')
const exec = Object.freeze({
  callId: call.callId,
  rootCallId: call.rootCallId ?? call.callId,
  token: Object.freeze({}),
  name: call.name,
  arguments: Object.freeze(call.arguments),
  signal: new AbortController().signal,
})
let nexts = 0
const decision = await listener(exec, async () => {
  nexts += 1
  return { kind: 'allow' }
})
let ran = null
if (decision?.kind === 'allow' && exec.name === 'bash') {
  const result = spawnSync('/bin/sh', ['-c', exec.arguments.command], { stdio: ['ignore', 'ignore', 'ignore'] })
  ran = result.status
}
process.stdout.write(`${JSON.stringify({ decision, nexts, ran })}\n`)
