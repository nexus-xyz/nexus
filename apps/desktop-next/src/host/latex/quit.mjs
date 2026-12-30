// Run with node src/host/latex/quit.mjs on macOS or Linux. SIGKILL can take 180 CPU seconds.
import assert from 'node:assert/strict'
import childProcess, { fork } from 'node:child_process'
import { EventEmitter, once } from 'node:events'
import { cp, mkdir, mkdtemp, realpath, rm, writeFile } from 'node:fs/promises'
import { syncBuiltinESMExports } from 'node:module'
import { homedir } from 'node:os'
import { join, resolve } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'
import { build } from 'vite'

// Exercise the host's real signal handlers and the same request a window sends.
// Supply a local folder and an installed cache without an account or a session server.
async function buildHost(root) {
  const fixture = join(import.meta.dirname, 'paper-fixture.js')
  await build({
    configFile: false, logLevel: 'error',
    build: { ssr: 'src/host/index.ts', outDir: root, emptyOutDir: false, target: 'node22' },
    resolve: { alias: { '@shared': resolve('src/shared') } },
    define: { __NEXUS_BOARD_PILOT__: 'null' },
    plugins: [{
      name: 'local-paper',
      enforce: 'pre',
      resolveId(id) {
        if (id === './latex/service') return fixture
      },
      load(id) {
        if (id !== fixture) return
        return `
          import { LatexService as Service } from './service.ts'
          import { guardOf } from './guard.ts'
          import { join } from 'node:path'
          const guard = process.env.NEXUS_NO_NESTED_SANDBOX === '1' ? await guardOf('linux') : undefined
          export class LatexService extends Service {
            constructor(parts) {
              const cache = join(process.env.HOME, 'cache')
              super({
                ...parts, guard, engine: { sessionFolder: async () => process.env.HOME, trusted: async () => true },
                packages: {
                  ready: async () => {}, program: () => join(parts.shipped, 'tectonic'),
                  env: () => ({ TECTONIC_CACHE_DIR: cache }), folders: { read: [cache], write: [cache] },
                  recipe: async () => ({ args: [], beside: {} }),
                },
              })
            }
          }
        `
      },
    }],
  })
}

async function windowRequest(host) {
  const spawn = childProcess.spawn
  childProcess.spawn = (...args) => {
    const child = spawn(...args)
    if (args[1]?.includes('--synctex')) {
      let sent = false
      for (const pipe of [child.stdout, child.stderr]) pipe.on('data', chunk => {
        if (sent || !String(chunk).includes('Running TeX')) return
        sent = true
        process.send({ pid: child.pid })
      })
    }
    return child
  }
  syncBuiltinESMExports()
  const main = Object.assign(new EventEmitter(), { postMessage() {} })
  process.parentPort = main
  await import(host).catch(error => { process.send({ error: String(error) }) })
  const port = Object.assign(new EventEmitter(), {
    start() {},
    postMessage(message) {
      if (message.kind === 'res' && !message.value?.view) process.send({ error: message })
      if (message.event === 'latex.state' && message.payload.phase === 'idle') process.send({ error: message.payload })
    },
  })
  main.emit('message', { data: { kind: 'config', appVersion: '0.0.0', packaged: false }, ports: [] })
  main.emit('message', { data: { kind: 'policy', localSessions: false }, ports: [] })
  main.emit('message', { data: { kind: 'attach', windowId: 1 }, ports: [port] })
  port.emit('message', { data: { kind: 'req', id: 1, method: 'latex.open', params: { place: 'paper', path: 'main.tex' } }, ports: [] })
}

function alive(pid) {
  try {
    process.kill(pid, 0)
    return true
  } catch (error) {
    if (error.code !== 'ESRCH') throw error
    return false
  }
}

async function check(root, host, signal) {
  const child = fork(import.meta.filename, [host], {
    env: {
      HOME: root, NEXUS_DESKTOP_DATA_DIR: join(root, 'data'),
      NEXUS_ELECTRON_LATEX: process.env.NEXUS_ELECTRON_LATEX ?? resolve('resources/latex'),
      NEXUS_NO_NESTED_SANDBOX: process.env.NEXUS_NO_NESTED_SANDBOX,
    },
  })
  const exited = once(child, 'exit')
  let pid
  try {
    const [message] = await once(child, 'message', { signal: AbortSignal.timeout(30000) })
    assert(message.pid, JSON.stringify(message.error))
    pid = message.pid
    assert(alive(pid))
    const start = performance.now()
    child.kill(signal)
    const [code, reason] = await exited
    if (signal === 'SIGTERM') assert.equal(code, 0)
    else assert.equal(reason, signal)
    const limit = signal === 'SIGTERM' ? 1000 : 600000
    while (alive(pid) && performance.now() - start < limit) await wait(signal === 'SIGTERM' ? 5 : 250)
    assert(!alive(pid), 'compiler survived ' + signal)
    console.info(signal, 'compiler gone in', Math.round(performance.now() - start), 'ms')
  } finally {
    if (child.exitCode == null && !child.signalCode) child.kill('SIGKILL')
    if (pid && alive(pid)) process.kill(pid, 'SIGKILL')
  }
}

if (process.send) await windowRequest(process.argv[2])
else {
  await mkdir('out', { recursive: true })
  const root = await realpath(await mkdtemp('out/quit-'))
  try {
    const host = join(root, 'index.js')
    await buildHost(root)
    const seed = process.env.TECTONIC_CACHE_DIR ?? join(homedir(), 'Library/Caches/TectonicProject.Tectonic')
    await cp(seed, join(root, 'cache'), { recursive: true })
    await writeFile(join(root, 'main.tex'), '\\documentclass{article}\n\\begin{document}\n\\loop\\iftrue\\repeat\n\\end{document}')
    for (const signal of ['SIGTERM', 'SIGKILL']) await check(root, host, signal)
  } finally {
    await rm(root, { recursive: true, force: true })
  }
}
