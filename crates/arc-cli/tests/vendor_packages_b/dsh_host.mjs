// Lane B fixture host for the installed DeepSeek Harness bundle (VND-003).
// It composes the dedicated `arc` profile the way the documented launcher
// does (apps/cli/reference/README.md, "Profile boot"): read
// $DSH_HOME/profiles/arc/package.json, apply each out-of-tree bundle's
// dsh.bundle.patch layer in dsh.profile.bundles order, then the profile's
// own cordis.patch.yml, then the home-level $DSH_HOME/cordis.patch.yml;
// later layers win per row id. In-box @deepseek-ai bundles resolve from the
// dsh installation, which the fixture does not ship, so they contribute no
// rows here. Out-of-tree bundles resolve from the profile's node_modules
// through Node resolution, and each row's plugin module is loaded as Cordis
// would (exports name and apply(ctx)). It then calls the documented
// 'tools/pre-execute'(exec, next) waterfall once with only documented
// ToolExecution fields; an allowed bash call runs its command once through
// /bin/sh, a denied call runs nothing. Prints { decision, nexts, ran }.
// argv: <call.json>; call = { callId, rootCallId?, name, arguments }.
import { spawnSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { pathToFileURL } from 'node:url'

const call = JSON.parse(readFileSync(process.argv[2], 'utf8'))
const home = process.env.DSH_HOME || `${process.env.HOME}/.dsh`
const profileDir = `${home}/profiles/arc`
const manifest = JSON.parse(readFileSync(`${profileDir}/package.json`, 'utf8'))
const bundles = manifest?.dsh?.profile?.bundles ?? []

// Minimal reader for the documented patch rows: a YAML list of inserts
// `- id: <id>` with `name: <package-or-absolute-path>` (publish.md).
function rows(text) {
  const out = []
  let current = null
  for (const line of text.split('\n')) {
    const id = line.match(/^\s*- id:\s*(.+)$/)
    const name = line.match(/^\s*name:\s*(.+)$/)
    if (id) {
      current = { id: id[1].trim() }
      out.push(current)
    } else if (name && current) {
      current.name = name[1].trim().replace(/^'|'$/g, '').replace(/''/g, "'")
    }
  }
  return out
}

const layers = []
for (const name of bundles) {
  if (name.startsWith('@deepseek-ai/')) continue
  const pkgDir = `${profileDir}/node_modules/${name}`
  const pkg = JSON.parse(readFileSync(`${pkgDir}/package.json`, 'utf8'))
  const patch = pkg?.dsh?.bundle?.patch
  if (typeof patch !== 'string') throw new Error(`bundle ${name} declares no dsh.bundle.patch`)
  layers.push(rows(readFileSync(`${pkgDir}/${patch}`, 'utf8')))
}
for (const file of [`${profileDir}/cordis.patch.yml`, `${home}/cordis.patch.yml`]) {
  if (existsSync(file)) layers.push(rows(readFileSync(file, 'utf8')))
}
const byId = new Map()
for (const layer of layers) for (const row of layer) byId.set(row.id, row)

const require = createRequire(`${profileDir}/package.json`)
const listeners = new Map()
const ctx = {
  on(event, listener) {
    listeners.set(event, listener)
    return () => listeners.delete(event)
  },
}
for (const row of byId.values()) {
  const entry = row.name.startsWith('/') ? pathToFileURL(row.name).href : require.resolve(row.name)
  const plugin = await import(entry)
  if (typeof plugin.apply !== 'function') throw new Error(`not a Cordis plugin: ${row.name}`)
  plugin.apply(ctx)
}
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