import { createServer, request as ask } from 'node:http'
import { existsSync } from 'node:fs'
import { mkdir, writeFile } from 'node:fs/promises'
import { resolve } from 'node:path'
import WebSocket, { WebSocketServer } from 'ws'
import { startFake } from './fake/server'
import { spawn } from 'node:child_process'
import electron from 'electron'
import { fakeEnv } from './env'
import { needScreen } from './launch'

// `npm run build && npx tsx dev/quiet.ts [world] [address] [on|off]`: the built app stands open and nobody touches it.
// Everything that it asks of Nexus's server is counted, by who asks and what, first with the window on screen and then with
// it hidden. Without words it does each of `ROOMS` side by side, and exits with 1 when the app asks more than `MOST`: each
// new thing that is read by the clock adds to what every person's app asks all day. `off`: the server has the core protocol
// switched off, and answers 503. With NEXUS_HOST_BINARY the real engine runs beside it. The numbers go to out/quiet/.
//
// It takes 7 minutes: what is read once in two minutes has to come more than once.

/** The most calls a minute of the app itself. */
const MOST = { open: 10, hidden: 2 }
/** A sign of life on each connection, which the server sets the time of. One connection is the page's, one the host's. */
const MOST_PINGS = 6
const MINUTES = { open: 4, hidden: 2 }
const ROOMS = [
  ['default', '/', 'on'],
  ['default', '/', 'off'],
  ['default', '/session/cs_docs', 'on'],
]

needScreen()
const [world, address = '/', core = 'on'] = process.argv.slice(2)
if (!world) {
  const one = (room: string[]) => new Promise<boolean>((done) => spawn(process.execPath, [...process.execArgv, process.argv[1]!, ...room], { stdio: 'inherit' }).on('close', (code) => done(code === 0)))
  process.exit((await Promise.all(ROOMS.map(one))).every(Boolean) ? 0 : 1)
}
const fake = await startFake()
const target = new URL(fake.origin)

/** What came, by line. `at`: ms since the count began. */
let seen: { at: number; what: string }[] = []
let since = Date.now()
const note = (what: string) => void seen.push({ at: Date.now() - since, what })
const short = (path: string) => path.replace(/^\/w\/[^/]+/, '').replace(/\?.*/, '').replace(/\/[a-z]+_[A-Za-z0-9_-]+|\/[0-9a-f-]{12,}/g, '/…')
const who = (headers: NodeJS.Dict<string | string[]>) => String(headers['x-nexus-client'] ?? headers['user-agent'] ?? '?').slice(0, 40)

const server = createServer((from, to) => {
  note(`${who(from.headers)} · ${from.method} ${short(from.url ?? '')}`)
  const on = ask({ host: target.hostname, port: target.port, path: from.url, method: from.method, headers: from.headers }, (answer) => {
    to.writeHead(answer.statusCode ?? 502, answer.headers)
    answer.pipe(to)
  })
  on.on('error', () => to.destroy())
  to.on('close', () => on.destroy())
  from.pipe(on)
})
const sockets = new WebSocketServer({ noServer: true })
server.on('upgrade', (from, socket, head) => {
  const path = short(from.url ?? '')
  note(`${who(from.headers)} · DIAL ${path}`)
  if (core === 'off' && path === '/v1/core') {
    const body = '{"error":{"type":"server_error","code":"core_socket_off","message":"Off."}}'
    return void socket.end(`HTTP/1.1 503 Service Unavailable\r\ncontent-type: application/json\r\ncontent-length: ${body.length}\r\nconnection: close\r\n\r\n${body}`)
  }
  sockets.handleUpgrade(from, socket, head, (page) => {
    const on = new WebSocket(`ws://${target.host}${from.url}`)
    const early: string[] = []
    page.on('message', (data) => {
      const text = String(data as Buffer)
      let call = 'a frame'
      try {
        const frame = JSON.parse(text) as { call?: string; hello?: unknown }
        call = frame.call ?? (frame.hello ? 'hello' : 'a frame')
      } catch {}
      note(`${who(from.headers)} · ${path} ${call}`)
      if (on.readyState === WebSocket.OPEN) on.send(text)
      else early.push(text)
    })
    on.on('open', () => early.splice(0).forEach((text) => on.send(text)))
    on.on('message', (data) => page.readyState === WebSocket.OPEN && page.send(String(data as Buffer)))
    page.on('close', () => on.close())
    on.on('close', () => page.close())
    for (const one of [page, on]) one.on('error', () => {})
  })
})
await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
const own = `http://127.0.0.1:${(server.address() as { port: number }).port}`

const host = process.env.NEXUS_HOST_BINARY && resolve(process.env.NEXUS_HOST_BINARY)
// Not through Playwright: it tells a page that it is on screen, whatever the window does. Main is asked over its inspector.
const { env, remove } = await fakeEnv(fake.at(world).replace(fake.origin, own), host && existsSync(host) ? () => Promise.resolve({ NEXUS_HOST_BINARY: host }) : undefined)
const app = spawn(electron as unknown as string, ['--no-sandbox', '--inspect=127.0.0.1:0', '.'], { env, stdio: ['ignore', 'ignore', 'pipe'] })
const inspector = await new Promise<string>((found) => {
  let said = ''
  app.stderr.on('data', (data) => {
    said += String(data)
    const at = /ws:\/\/\S+/.exec(said)
    if (at) found(at[0])
  })
})
const line = new WebSocket(inspector)
await new Promise((done) => line.once('open', done))
let asked = 0
const inMain = <T>(code: string) =>
  new Promise<T>((done, fail) => {
    const id = ++asked
    line.on('message', function hear(data) {
      const answer = JSON.parse(String(data as Buffer)) as { id?: number; result?: { result?: { value?: T }; exceptionDetails?: unknown } }
      if (answer.id !== id) return
      line.off('message', hear)
      if (answer.result?.exceptionDetails) fail(new Error(JSON.stringify(answer.result.exceptionDetails).slice(0, 600)))
      else done(answer.result?.result?.value as T)
    })
    line.send(JSON.stringify({ id, method: 'Runtime.evaluate', params: { expression: `(() => { const { BrowserWindow } = process.getBuiltinModule('module').createRequire(process.cwd() + '/')('electron'); const win = BrowserWindow.getAllWindows()[0]; return ${code} })()`, awaitPromise: true, returnByValue: true } }))
  })
const inPage = <T>(code: string) => inMain<T>(`win.webContents.executeJavaScript(${JSON.stringify(code)})`)

const wait = (ms: number) => new Promise((done) => setTimeout(done, ms))
const lines: string[] = []
const wrong: string[] = []
/** Whose call it is. Dials are not judged: how often a refused connection tries again is `services/core`'s. */
const kindOf = (what: string) => (what.startsWith('desktop-host') ? 'engine' : what.includes('· DIAL') ? 'dials' : what.endsWith(' ping') ? 'pings' : 'app')
async function count(name: 'open' | 'hidden') {
  seen = []
  since = Date.now()
  const minutes = MINUTES[name]
  await wait(minutes * 60_000)
  const all = new Map<string, number[]>()
  for (const { at, what } of seen) all.set(what, [...(all.get(what) ?? []), at])
  const state = await inPage<string>('document.visibilityState')
  const by = { app: 0, pings: 0, dials: 0, engine: 0 }
  for (const { what } of seen) by[kindOf(what)] += 1 / minutes
  const room = `${world} ${address}, core ${core}, ${name}`
  lines.push(`## ${room}: the app ${by.app.toFixed(1)} a minute, pings ${by.pings.toFixed(1)}, dials ${by.dials.toFixed(1)}, the engine ${by.engine.toFixed(1)}`)
  for (const [what, times] of [...all].sort((a, b) => b[1].length - a[1].length)) lines.push(`${(times.length / minutes).toFixed(1).padStart(7)} a minute  ${what}   at ${times.slice(0, 8).map((at) => Math.round(at / 1000)).join(', ')} s`)
  lines.push('')
  if (state !== (name === 'open' ? 'visible' : 'hidden')) wrong.push(`${room}: the page says it is ${state}, so this count says nothing`)
  if (by.app === 0) wrong.push(`${room}: no call came at all, so the app did not run`)
  if (by.app >= MOST[name]) wrong.push(`${room}: the app asks ${by.app.toFixed(1)} times a minute, and ${MOST[name]} is too many. The list above says what`)
  if (by.pings > MOST_PINGS) wrong.push(`${room}: ${by.pings.toFixed(1)} pings a minute: is there one more connection?`)
}
since = Date.now()
await wait(10_000)
await inPage(`void (location.hash = ${JSON.stringify(address)})`)
await wait(50_000)
lines.push(`first minute: ${seen.length} in all`)
await count('open')
await inMain('win.hide()')
await wait(5_000)
await count('hidden')
for (const one of wrong) lines.push(`✗ ${one}`)
console.log(lines.join('\n'))
await mkdir('out/quiet', { recursive: true })
await writeFile(`out/quiet/${`${world}${address}`.replace(/\W+/g, '-')}-${core}.txt`, lines.join('\n'))
app.kill()
await wait(3_000)
await remove()
server.close()
await fake.close()
process.exit(wrong.length ? 1 : 0)
