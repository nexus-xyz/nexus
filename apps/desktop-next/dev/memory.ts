import { execFileSync, spawn } from 'node:child_process'
import { appendFileSync, createWriteStream, readdirSync, readFileSync, readlinkSync, statSync } from 'node:fs'
import { mkdir, writeFile } from 'node:fs/promises'
import { loadavg } from 'node:os'
import { join } from 'node:path'
import type { Page } from 'playwright-core'
import type { Api, CallArgs, Method } from '../src/shared/contract'
import { MANY } from './fake/worlds/busy'
import { startFake } from './fake/server'
import { startSite } from './desktop/site'
import { engine } from './engine-open'
import { launch, needScreen } from './launch'
import { PROBE, sample } from './probe'

// `npm run memory [minutes]` (after `npm run build`): the same round of work again and again, and what is left in memory
// after each. A round opens and scrolls a dozen sessions, reads a very long one, streams a long answer, and opens and
// closes terminals, side-pane tools and Browser tabs. A round leaves nothing behind that the next one adds to, so a
// number that climbs from round to round is a leak. It counts objects after a garbage collection, so load does not
// change it. A few minutes show a leak of a session or a tab; `npm run memory 60` shows a slow one. The numbers go to
// out/memory.json, and one line a round to out/memory.jsonl. `SNAP=3,30` keeps heap snapshots after those rounds
// (dev/heapdiff.ts compares two). `PARTS=org,settings` runs only those parts of a round. `ENGINE=1` works on the real
// engine (NEXUS_HOST_BINARY or resources/bin) and also reads its memory and the size of its files. `REST=60` then lets the app stand for that many minutes and reads what it did.
//
// `npx tsx dev/memory.ts check` is the short run of each day: the parts that leave nothing behind, eight times. It fails
// when event listeners or open connections climb from round to round. Both are counted, so load does not change them.

needScreen()
/** The name of its files in out/, so that two runs can go side by side. */
const OUT = process.env.OUT ?? 'memory'
const CHECK = process.argv[2] === 'check'
/** What the daily check lets one round add. Two numbers that end rounds apart differ by a few at rest. */
const LIMITS = { listeners: 3, ports: 1 }
const minutes = CHECK ? 0 : Number(process.argv[2] ?? 4)
const ROUNDS = Number(process.env.ROUNDS ?? (CHECK ? 8 : 4))
const PART_NAMES = process.env.PARTS?.split(',') ?? (CHECK ? ['org', 'menus', 'search', 'settings'] : undefined)
const fake = await startFake()
const site = await startSite()
const world = fake.at('busy')
const host = process.env.ENGINE ? engine() : undefined
if (process.env.ENGINE && !host) throw new Error('No engine: set NEXUS_HOST_BINARY')
/** As dev/engine-open.ts: the real engine, with a made-up agent. */
const realEngine = async (home: string) => {
  await mkdir(join(home, 'bin'))
  await writeFile(join(home, 'bin', 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${join(import.meta.dirname, 'steps-agent.mjs')}' "$@"\n`, { mode: 0o755 })
  return { NEXUS_HOST_BINARY: host!, PATH: `${join(home, 'bin')}:/usr/bin:/bin` }
}
const { page, close, app, home } = await launch(host ? fake.at('empty') : world, '/', host ? realEngine : undefined)
page.setDefaultTimeout(90_000)
const cdp = await app.context().newCDPSession(page)
await cdp.send('Performance.enable')
const errors: string[] = []
page.on('pageerror', (error) => errors.push(String(error)))

/** Counts the timers that wait, the intervals that run and the sockets and ports that are open in the page. */
const COUNTS = `(() => {
  const timeouts = new Set(), intervals = new Set(), sockets = new Set()
  const { setTimeout: later, clearTimeout: not, setInterval: every, clearInterval: stop, WebSocket: Socket } = window
  window.setTimeout = (fn, ms, ...rest) => { const id = later(typeof fn === 'function' ? (...all) => { timeouts.delete(id); fn(...all) } : fn, ms, ...rest); timeouts.add(id); return id }
  window.clearTimeout = (id) => { timeouts.delete(id); not(id) }
  window.setInterval = (...all) => { const id = every(...all); intervals.add(id); return id }
  window.clearInterval = (id) => { intervals.delete(id); stop(id) }
  window.WebSocket = class extends Socket { constructor(...all) { super(...all); sockets.add(this); this.addEventListener('close', () => sockets.delete(this)) } }
  window.counts = () => ({ timeouts: timeouts.size, intervals: intervals.size, pageSockets: sockets.size })
})()`
await app.context().addInitScript(COUNTS)
await app.context().addInitScript(PROBE)
await page.reload()
await page.locator('html[data-ready]').waitFor()

/** Open sockets and files of the app's processes. Linux only. */
function handles(pids: number[]) {
  let sockets = 0
  let files = 0
  for (const pid of pids) {
    try {
      for (const fd of readdirSync(`/proc/${pid}/fd`)) {
        files++
        try {
          if (readlinkSync(`/proc/${pid}/fd/${fd}`).startsWith('socket:')) sockets++
        } catch {}
      }
    } catch {}
  }
  return { sockets, files }
}
/** Memory that is the process's own: the working set also counts what it shares and what the system may take back. */
function own(pid: number) {
  try {
    return Math.round(Number(/RssAnon:\s+(\d+)/.exec(readFileSync(`/proc/${pid}/status`, 'utf8'))?.[1] ?? 0) / 1024)
  } catch {
    return 0
  }
}
/** Bytes of every file under a folder, in KB. */
function sizeOf(folder: string): number {
  let sum = 0
  for (const one of readdirSync(folder, { withFileTypes: true, recursive: true })) {
    try {
      if (one.isFile()) sum += statSync(join(one.parentPath, one.name)).size
    } catch {}
  }
  return Math.round(sum / 1024)
}
/** A number about every object of one kind that the page still holds. */
async function held(kind: 'Node' | 'MessagePort', count: string) {
  const { result: prototype } = await cdp.send('Runtime.evaluate', { expression: `${kind}.prototype` })
  const { objects } = await cdp.send('Runtime.queryObjects', { prototypeObjectId: prototype.objectId! })
  const { result } = await cdp.send('Runtime.callFunctionOn', { objectId: objects.objectId!, functionDeclaration: count, returnByValue: true })
  await cdp.send('Runtime.releaseObject', { objectId: objects.objectId! })
  await cdp.send('Runtime.releaseObject', { objectId: prototype.objectId! })
  return result.value as number
}
/** Elements and texts that are out of the page and still held. */
const detached = () => held('Node', 'function () { return this.filter((one) => { try { return one.isConnected === false } catch { return false } }).length }')
/** Ends of connections, open or not: a closed one that the page lets go is collected. */
const ports = () => held('MessagePort', 'function () { return this.length }')
/** The same three acts after each round: a long session, the palette, Settings. In ms to the picture that shows it. */
async function three() {
  const shows = async (test: string, act: () => Promise<unknown>) => (await sample(page, cdp, test, act, 100)).ms
  await page.evaluate(() => void (location.hash = '/'))
  await page.waitForTimeout(300)
  const session = await shows(`document.querySelector('main [data-view]:not([inert])')?.dataset.view?.includes('cs_long')`, () => page.evaluate(() => void (window.probe.t0 = performance.now(), (location.hash = '/session/cs_long'))))
  await page.waitForTimeout(500)
  const palette = await shows(`!!document.querySelector('[role=listbox][aria-label=Results] [role=option]')`, () => page.keyboard.press('Control+k'))
  await page.keyboard.press('Escape')
  await page.waitForTimeout(300)
  const settings = await shows(`document.querySelector('main [data-view]:not([inert])')?.dataset.view?.includes('settings')`, () => page.keyboard.press('Control+,'))
  await page.keyboard.press('Escape')
  await page.waitForTimeout(300)
  return { session, palette, settings }
}

interface Left {
  round: number
  minute: number
  load: number
  heapMb: number
  /** The JavaScript heap of the main process. */
  mainHeapMb: number
  nodes: number
  listeners: number
  detached: number
  ports: number
  timeouts: number
  intervals: number
  pageSockets: number
  engineMb?: number
  filesKb?: number
  subscriptions: number
  engineClients: number
  sockets: number
  files: number
  /** Websites that are still open. */
  contents: number
  /** Working set by process, in MB. The system decides when to take it back, so it says less than the heap. */
  processes: Record<string, number>
  /** Memory that is each process's own, in MB. */
  own: Record<string, number>
  ms?: Awaited<ReturnType<typeof three>>
}
async function left(round: number): Promise<Left> {
  // Twice: what a finalizer frees goes with the second.
  for (let i = 0; i < 2; i++) {
    await cdp.send('HeapProfiler.collectGarbage')
    await page.waitForTimeout(300)
  }
  const { metrics } = await cdp.send('Performance.getMetrics')
  const of = (name: string) => metrics.find((one) => one.name === name)?.value ?? 0
  const main = await app.evaluate(({ app, webContents }) => ({
    contents: webContents.getAllWebContents().length,
    heapMb: Math.round(process.memoryUsage().heapUsed / 1e5) / 10,
    all: app.getAppMetrics().map(({ type, name, pid, memory }) => ({ name: name ?? type, pid, mb: Math.round(memory.workingSetSize / 1024) })),
  }))
  // The renderers of websites get a new number each time, so they add up under one name.
  const by = (of: (one: (typeof main.all)[number]) => number) => main.all.reduce<Record<string, number>>((sum, one) => ({ ...sum, [one.name]: (sum[one.name] ?? 0) + of(one) }), {})
  const counted = await page.evaluate(() => (window as unknown as { counts(): { timeouts: number; intervals: number; pageSockets: number } }).counts())
  const held = await fake.held(world)
  return { round, minute: Math.round((Date.now() - started) / 6_000) / 10, load: Math.round(loadavg()[0]! * 10) / 10, heapMb: Math.round(of('JSHeapUsedSize') / 1e5) / 10, mainHeapMb: main.heapMb, nodes: of('Nodes'), listeners: of('JSEventListeners'), detached: await detached(), ports: await ports(), ...counted, subscriptions: held.subscriptions, engineClients: held.clients, ...handles(main.all.map(({ pid }) => pid)), contents: main.contents, ...(host && { engineMb: own(Number(readFileSync(join(home, 'nexus', 'run', 'host.lock'), 'utf8'))), filesKb: sizeOf(join(home, 'nexus')) }), processes: by((one) => one.mb), own: by((one) => own(one.pid)) }
}
/** Heap snapshots of the page and of the main process, for dev/heapdiff.ts. */
async function snapshot(name: string) {
  const file = createWriteStream(`out/${name}.heapsnapshot`)
  const write = ({ chunk }: { chunk: string }) => void file.write(chunk)
  cdp.on('HeapProfiler.addHeapSnapshotChunk', write)
  await cdp.send('HeapProfiler.takeHeapSnapshot', { reportProgress: false })
  cdp.off('HeapProfiler.addHeapSnapshotChunk', write)
  await new Promise<void>((done) => file.end(done))
  await app.evaluate((_, to) => void process.getBuiltinModule('node:v8').writeHeapSnapshot(to), join(process.cwd(), `out/${name}-main.heapsnapshot`))
}

const open = async (session: string, words: string) => {
  await page.evaluate((id) => void (location.hash = `/session/${id}`), session)
  await page.getByRole('log').locator('visible=true').first().waitFor()
  // A session opens where the person left it.
  await page.waitForTimeout(300)
  const toEnd = page.getByRole('button', { name: 'Go to the end' }).locator('visible=true')
  if (await toEnd.count()) await toEnd.first().click({ timeout: 3_000 }).catch(() => undefined)
  await page.getByRole('log').getByText(words).first().waitFor()
}
const scroll = async (times: number) => {
  await page.getByRole('log').hover()
  for (let i = 0; i < times; i++) {
    await page.mouse.wheel(0, i < times / 2 ? -1200 : 1500)
    await page.waitForTimeout(30)
  }
}
const call = <M extends Method>(page: Page, method: M, ...args: CallArgs<M>) =>
  page.evaluate(([name, params]) => (window.nexus!.call as (method: string, params: unknown) => Promise<unknown>)(name, params), [method as string, args[0] as unknown] as const) as Promise<Api[M]['result']>

const box = () => page.locator('main textarea:not([inert] *)')
/** What a round does. `PARTS=org,settings` runs only those, to find what a number that climbs belongs to. */
const PARTS: Record<string, (at: number) => Promise<void>> = {
  async sessions(at) {
    for (const [i, id] of MANY.entries()) {
      // A session that got a long answer in an earlier round ends with other words.
      await open(id, i < at && chosen.includes('stream') ? 'Tell me if you want' : `Step 60 of work ${i + 1} is done.`)
      await scroll(6)
    }
    await open('cs_long', 'Module 150 uses')
    await scroll(30)
  },
  async stream(at) {
    // A long answer, in another session each time.
    const work = at % MANY.length
    await open(MANY[work]!, at < MANY.length ? `Step 60 of work ${work + 1} is done.` : 'Tell me if you want')
    await box().fill('stream')
    await box().press('Enter')
    await page.getByRole('log').getByRole('heading', { name: 'Part 60', exact: true }).last().waitFor({ timeout: 180_000 })
    // The turn has ended: the next round finds it at rest.
    await page.getByRole('log').getByText('Tell me if you want').last().waitFor({ timeout: 60_000 })
    await page.getByRole('button', { name: 'Stop', exact: true }).waitFor({ state: 'detached', timeout: 60_000 })
  },
  async terminals() {
    // Terminals, and tools of the side pane.
    await open('cs_bench', 'Done. The redirect keeps')
    const pane = page.getByRole('button', { name: 'Show the side pane' })
    if (await pane.isVisible()) await pane.click()
    // The panel keeps what it showed, and the key hides one that shows.
    await page.waitForTimeout(500)
    if (!(await page.getByRole('tabpanel', { name: 'Terminal 1' }).isVisible())) await page.keyboard.press('Control+Backquote')
    await page.getByRole('tabpanel', { name: 'Terminal 1' }).getByText('git status').first().waitFor()
    for (let i = 0; i < 3; i++) {
      await page.getByRole('button', { name: 'New terminal' }).click()
      await page.getByRole('tab', { name: 'Terminal 2' }).waitFor()
      await page.keyboard.type('echo hello from a shell that closes')
      await page.getByRole('button', { name: /^Close (this shell|Terminal 2)/ }).last().click({ force: true })
      await page.getByRole('tab', { name: 'Terminal 2' }).waitFor({ state: 'detached' })
    }
  },
  async changes() {
    await open('cs_bench', 'Done. The redirect keeps')
    await page.keyboard.press('Control+Shift+D')
    await page.waitForTimeout(400)
  },
  async browser() {
    await open('cs_bench', 'Done. The redirect keeps')
    // Browser tabs.
    for (let i = 0; i < 4; i++) await call(page, 'app.web.open', { session: 'cs_bench', address: `${site.url}/next`, newTab: true })
    await page.waitForTimeout(600)
    const state = (await call(page, 'app.web.watch', { session: 'cs_bench', on: true }))
    for (const { id } of state?.tabs ?? []) await call(page, 'app.web.close', { session: 'cs_bench', tab: id })
  },
  async search() {
    await open('cs_long', 'Module 150 uses')
    // The palette, and Settings.
    // A Browser tab may have had the keys.
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]?.webContents.focus())
    await box().click()
    await page.keyboard.press('Control+K')
    await page.getByRole('dialog').first().waitFor()
    await page.keyboard.press('Escape')
  },
  async settings() {
    await page.evaluate(() => void (location.hash = '/settings'))
    await page.waitForTimeout(300)
  },
  async menus() {
    // Menus and the model picker.
    await open('cs_long', 'Module 150 uses')
    await page.getByRole('button', { name: 'Session options' }).locator('visible=true').first().click()
    await page.getByRole('menu').waitFor()
    await page.keyboard.press('Escape')
    await box().click()
    await page.keyboard.press('Control+/')
    await page.getByRole('listbox', { name: 'Models' }).getByRole('option').first().waitFor()
    await page.keyboard.press('Escape')
  },
  async org() {
    // Another organization, and back.
    for (const name of ['Beta Labs', 'Acme']) {
      await page.getByRole('button', { name: /^Sam/ }).first().click()
      await page.getByRole('menuitemcheckbox', { name: new RegExp(name) }).click()
      await page.getByRole('button', { name: name === 'Acme' ? /^Sam.*Acme/ : /^Sam.*Beta/ }).waitFor()
      await page.waitForTimeout(800)
    }
  },
}
/** On the real engine. The first `CREATE` rounds each add a session; after them nothing is added but a shell that closes. */
const CREATE = Number(process.env.CREATE ?? 10)
const made: string[] = []
const REAL: typeof PARTS = {
  async create(at) {
    if (at >= CREATE) return
    await page.evaluate(() => void (location.hash = '/'))
    await page.getByText('What should we build?').waitFor()
    await box().fill('long shift 1 of 20')
    await box().press('Enter')
    await page.locator('[role=log]:not([inert] *)').getByText('marker-1-20').last().waitFor()
    await page.getByRole('button', { name: 'Stop', exact: true }).waitFor({ state: 'detached' })
    made.push(await page.evaluate(() => location.hash.slice(1)))
  },
  async switch() {
    for (const path of made.slice(-12)) {
      await page.evaluate((to) => void (location.hash = to), path)
      await page.locator('[role=log]:not([inert] *)').getByText('marker-1-20').last().waitFor()
    }
  },
  async terminals() {
    if (!(await page.getByRole('tabpanel', { name: 'Terminal 1' }).isVisible())) await page.keyboard.press('Control+Backquote')
    await page.getByRole('tabpanel', { name: 'Terminal 1' }).waitFor()
    await page.getByRole('button', { name: 'New terminal' }).click()
    await page.getByRole('tab', { name: 'Terminal 2' }).waitFor()
    await page.keyboard.type('echo hello from a shell that closes')
    await page.keyboard.press('Enter')
    await page.getByRole('button', { name: /^Close (this shell|Terminal 2)/ }).last().click({ force: true })
    await page.getByRole('tab', { name: 'Terminal 2' }).waitFor({ state: 'detached' })
    await page.keyboard.press('Control+Backquote')
  },
}
if (host) {
  const project = join(home, 'bakery')
  await mkdir(project)
  await writeFile(join(project, 'README.md'), '# Bakery\n')
  const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=Test', '-c', 'user.email=test@example.com', ...args], { cwd: project, stdio: 'ignore', env: { ...process.env, HOME: home } })
  git('init', '-b', 'main')
  git('add', '.')
  git('commit', '-m', 'First')
  await app.evaluate(({ dialog }, folder) => {
    dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] })
  }, project)
  await page.getByRole('button', { name: 'Open a folder' }).click()
  await page.getByRole('main').getByRole('button', { name: 'bakery' }).waitFor()
}
const chosen = PART_NAMES ?? Object.keys(host ? REAL : PARTS)
async function round(at: number) {
  for (const name of chosen) await (host ? REAL : PARTS)[name]!(at)
}

const seen: Left[] = []
const failed: string[] = []
let broken = 0
/** `SLOT=~/…/screen-slot.sh`: each round waits for a turn on a shared computer and gives it back. */
async function turn(): Promise<() => void> {
  if (!process.env.SLOT) return () => {}
  const held = spawn(process.env.SLOT, ['sh', '-c', 'echo go; read done'], { stdio: ['pipe', 'pipe', 'inherit'] })
  await new Promise((go, fail) => (held.stdout.once('data', go), held.once('exit', fail)))
  return () => held.stdin.end('done\n')
}
const started = Date.now()
const snaps = (process.env.SNAP ?? '').split(',').map(Number)
await mkdir('out', { recursive: true })
await writeFile(`out/${OUT}.jsonl`, '')
const end = Date.now() + minutes * 60_000
for (let at = 0; at < ROUNDS || Date.now() < end; at++) {
  const done = await turn()
  try {
    await round(at)
    broken = 0
  } catch (error) {
    await page.screenshot({ path: `out/${OUT}.png` })
    // One round that fails on a busy computer must not end a run of hours. Three in a row do.
    failed.push(`round ${at + 1}: ${String(error).split('\n')[0]}`)
    console.log(failed.at(-1))
    if (++broken === 3) throw error
    await page.keyboard.press('Escape')
  }
  // The same place each time: the state of the view must not count.
  await page.evaluate(() => void (location.hash = '/'))
  await page.waitForTimeout(500)
  const now = await left(at + 1)
  // They open views of their own, which would count for the part under test.
  if (!PART_NAMES && !host) now.ms = await three()
  seen.push(now)
  console.log(JSON.stringify(now))
  appendFileSync(`out/${OUT}.jsonl`, `${JSON.stringify(now)}\n`)
  if (snaps.includes(at + 1)) await snapshot(`round-${at + 1}`)
  done()
  await page.waitForTimeout(Number(process.env.PAUSE ?? 0) * 1_000)
}
/** Sessions stay open, and nobody touches the app. */
let rest: object | undefined
if (process.env.REST) {
  await page.evaluate(() => void (location.hash = '/session/cs_long'))
  await page.waitForTimeout(30_000)
  const use = async () => ({
    cpu: await app.evaluate(({ app }) => app.getAppMetrics().map(({ type, name, cpu }) => ({ name: name ?? type, seconds: cpu.cumulativeCPUUsage ?? 0, wakeups: cpu.idleWakeupsPerSecond }))),
    page: (await cdp.send('Performance.getMetrics')).metrics.find(({ name }) => name === 'TaskDuration')!.value,
  })
  fake.asked()
  const before = await use()
  const from = await left(seen.length + 1)
  const wakeups: Record<string, number[]> = {}
  const until = Date.now() + Number(process.env.REST) * 60_000
  while (Date.now() < until) {
    await page.waitForTimeout(30_000)
    for (const one of (await use()).cpu) (wakeups[one.name] ??= []).push(one.wakeups)
  }
  const after = await use()
  const asked = fake.asked()
  rest = {
    minutes: Number(process.env.REST),
    cpuSeconds: Object.fromEntries(after.cpu.map((one) => [one.name, Math.round((one.seconds - (before.cpu.find((was) => was.name === one.name)?.seconds ?? 0)) * 10) / 10])),
    wakeupsPerSecond: Object.fromEntries(Object.entries(wakeups).map(([name, all]) => [name, Math.round(all.reduce((a, b) => a + b, 0) / all.length)])),
    requests: asked.length,
    requestsByPath: Object.fromEntries(Object.entries(asked.reduce<Record<string, number>>((all, path) => ({ ...all, [path]: (all[path] ?? 0) + 1 }), {})).sort((a, b) => b[1] - a[1]).slice(0, 15)),
    from,
    to: await left(seen.length + 2),
  }
  console.log(JSON.stringify(rest))
}
await close()
site.close()
await fake.close()

/** How much one round adds, by the line that fits the rounds best. The first rounds load parts and fill caches. */
function climb(of: (one: Left) => number) {
  const rounds = seen.slice(Math.min(2, seen.length - 2))
  const middle = (rounds.length - 1) / 2
  const mean = rounds.reduce((sum, one) => sum + of(one), 0) / rounds.length
  const slope = rounds.reduce((sum, one, at) => sum + (at - middle) * (of(one) - mean), 0) / rounds.reduce((sum, _, at) => sum + (at - middle) ** 2, 0)
  return Math.round(slope * 100) / 100
}
const result = { at: new Date().toISOString(), minutes, failed, load: loadavg()[0], perRound: {
  heapMb: climb((s) => s.heapMb),
  mainHeapMb: climb((s) => s.mainHeapMb),
  nodes: climb((s) => s.nodes),
  listeners: climb((s) => s.listeners),
  detached: climb((s) => s.detached),
  ports: climb((s) => s.ports),
  timeouts: climb((s) => s.timeouts),
  intervals: climb((s) => s.intervals),
  subscriptions: climb((s) => s.subscriptions),
  sockets: climb((s) => s.sockets),
  engineMb: climb((s) => s.engineMb ?? 0),
  filesKb: climb((s) => s.filesKb ?? 0),
  files: climb((s) => s.files),
  ownMb: Object.fromEntries(Object.keys(seen.at(-1)!.own).map((name) => [name, climb((s) => s.own[name] ?? 0)])),
}, rest, first: seen[0], start: seen[Math.min(2, seen.length - 2)], end: seen.at(-1), errors: [...new Set(errors)], rounds: seen }
await mkdir('out', { recursive: true })
await writeFile(`out/${OUT}.json`, JSON.stringify(result, null, 2))
console.log(JSON.stringify({ ...result, rounds: seen.length }, null, 2))
if (!CHECK) process.exit(0)
const over = [
  ...Object.entries(LIMITS).flatMap(([name, most]) => {
    const added = result.perRound[name as keyof typeof LIMITS]
    return added > most ? [`${name}: ${added} more each round, and ${most} is the limit (${seen.map((one) => one[name as keyof typeof LIMITS]).join(', ')})`] : []
  }),
  ...failed,
  ...result.errors,
]
for (const line of over) console.log(`✗ ${line}`)
process.exit(over.length ? 1 : 0)
