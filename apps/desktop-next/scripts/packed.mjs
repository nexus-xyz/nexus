// What the checks of a packed app share (opens.mjs, updates.mjs): it starts as a person would start it, with a small
// program of ours that is named `claude` and comes first on the PATH, where the app looks for the person's own.
// Nothing in the app knows of these checks.
import { execFileSync, spawn } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { delimiter, dirname, join } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'
import { chromium } from 'playwright-core'

/** One that is free: another app on this computer may listen on a usual one. */
const freePort = () =>
  new Promise((found) => {
    const probe = createServer().listen(0, '127.0.0.1', () => {
      const { port } = probe.address()
      probe.close(() => found(port))
    })
  })

/** Asks again until it gets something. `ended` says why nothing will come any more. */
export async function until(what, look, { limit = 90_000, ended = () => undefined } = {}) {
  let last = ''
  for (const end = Date.now() + limit; Date.now() < end; await wait(250)) {
    if (ended()) throw new Error(`${what}: ${ended()}`)
    try {
      const got = await look()
      if (got) return got
    } catch (error) {
      last = ` ${error.message}`
    }
  }
  throw new Error(`${what}: not in ${limit / 1_000} s.${last}`)
}

/** Folders with a space in the name, as people have them: one for the agent, and a small project. */
export function madeFolders() {
  const made = mkdtempSync(join(tmpdir(), 'nexus packed-'))
  const bin = join(made, 'my programs')
  const project = join(made, 'small project')
  for (const folder of [bin, project]) mkdirSync(folder)
  const agent = join(dirname(fileURLToPath(import.meta.url)), '..', 'dev', 'steps-agent.mjs')
  if (process.platform === 'win32') writeFileSync(join(bin, 'claude.cmd'), `@"${process.execPath}" "${agent}" %*\r\n`)
  else writeFileSync(join(bin, 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${agent}' "$@"\n`, { mode: 0o755 })
  writeFileSync(join(project, 'README.md'), '# Small project\n')
  const git = (...words) => execFileSync('git', ['-c', 'user.name=Test', '-c', 'user.email=test@example.com', ...words], { cwd: project, stdio: 'ignore' })
  git('init', '-b', 'main')
  git('add', '.')
  git('commit', '-m', 'First')
  const drop = () => {
    try {
      rmSync(made, { recursive: true, force: true })
    } catch {
      // Windows keeps a folder that something still works in.
    }
  }
  return { bin, project, drop }
}

/** Starts the app. `page()` waits for its window. */
export async function startApp(program, { bin, env: more = {}, flags = [] }) {
  const port = await freePort()
  const env = { ...process.env, ...more }
  const path = Object.keys(env).find((name) => name.toUpperCase() === 'PATH') ?? 'PATH'
  env[path] = `${bin}${delimiter}${env[path]}`
  const app = spawn(program, [`--remote-debugging-port=${port}`, ...flags], { env, stdio: ['ignore', 'pipe', 'pipe'] })
  let said = ''
  let ended
  app.stdout.on('data', (part) => (said += part))
  app.stderr.on('data', (part) => (said += part))
  app.on('error', (error) => (ended = String(error)))
  app.on('exit', (code, signal) => (ended = `it ended with ${code ?? signal}`))
  const its = { ended: () => ended }
  return {
    app,
    ended: () => ended,
    said: () => said,
    until: (what, look, limit) => until(what, look, { ...its, ...(limit && { limit }) }),
    async page() {
      const over = await until('a page', () => chromium.connectOverCDP(`http://127.0.0.1:${port}`), its)
      return until('a page', () => over.contexts()[0].pages().find((one) => one.url().startsWith('app://')), its)
    },
  }
}

/** One call to the app itself. */
export const ask = (page, name, args) => page.evaluate(([name, args]) => globalThis.nexus.call(name, args), [name, args])

/** One call to the engine, over a connection of its own (docs/CORE-PROTOCOL.md). */
export const engine = (page, name, args) =>
  page.evaluate(
    ([name, args]) =>
      new Promise((answer, fail) => {
        const { port1, port2 } = new MessageChannel()
        port1.onmessage = ({ data }) => {
          if (typeof data !== 'string') return
          const got = JSON.parse(data)
          if (got.hello) port1.postMessage(JSON.stringify({ id: 1, call: name, args }))
          else if (got.id === 1 || got.error) {
            port1.close()
            if (got.error) fail(new Error(JSON.stringify(got.error)))
            else answer(got.ok)
          }
        }
        globalThis.postMessage({ kind: 'nexus:core-connect', server: 'local' }, globalThis.location.origin, [port2])
        port1.postMessage(JSON.stringify({ hello: { protocol: 2, client: { name: 'packed', version: '0' }, features: [] } }))
      }),
    [name, args],
  )
