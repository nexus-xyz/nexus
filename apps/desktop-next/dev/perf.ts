import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { cpus, loadavg } from 'node:os'
import type { Page } from 'playwright-core'
import { type Baseline, computer, type Measure, slower, tooBusy } from './baseline'
import { engine, type Opened, openOnEngine } from './engine-open'
import { startFake } from './fake/server'
import { launch, needScreen } from './launch'
import { keepSlow } from './slow'

// `npm run perf` (after `npm run build`): how long the app takes to open, and how smooth it stays while a session with
// more than 1,000 rows streams a long answer and the person types. The numbers go to out/perf.json.
//
// With a real engine (`NEXUS_HOST_BINARY`, or resources/bin/nexus-host) it also opens sessions of 20 and 800 rows on it:
// the fake one answers sooner, and its sessions have shorter turns. `npm run perf engine [whole]` does only that, and
// with `whole` for 11,200 rows too. That one has a limit, and every pull request runs it (.github/workflows/desktop-next.yml).
//
// `npm run perf save` keeps them as what this computer does. A later `npm run perf` compares, and exits with 1 when
// something got much slower. On a busy computer it says so, judges nothing and saves nothing.

needScreen()
const RUNS = 3
const BASE = 'node_modules/.cache/perf-base.json'
const busy = tooBusy()
const fake = await startFake()
const pick = (values: number[], part: number) => [...values].sort((a, b) => a - b)[Math.min(values.length - 1, Math.floor(values.length * part))] ?? 0
const round = (value: number) => Math.round(value * 10) / 10

/** A session opens in this many ms at the most, on a quiet computer and a real engine. On GitHub it was 186 on 2026-12-25. */
const OPENS = 350
const mode = process.argv[2]
const host = engine()
if (mode === 'engine') {
  if (!host) throw new Error('No engine: set NEXUS_HOST_BINARY')
  const real = table(await openOnEngine(host, fake, process.argv[3] === 'whole' ? 15 : 6, process.argv[3] === 'whole'))
  await fake.close()
  console.table(real)
  // The computers of GitHub do nothing else: what they are busy with is what came just before this.
  if (busy && !process.env.CI) {
    console.log(`Not judged. ${busy}`)
    process.exit(0)
  }
  const late = Object.entries(real).filter(([, { ms }]) => ms > OPENS)
  console.log(late.length ? `Over ${OPENS} ms: ${late.map(([kind]) => kind).join('; ')}` : `All under ${OPENS} ms.`)
  process.exit(late.length ? 1 : 0)
}

/** The middle of the openings of each kind. */
function table(all: readonly Opened[]) {
  const kinds = new Map<string, Opened[]>()
  for (const one of all) {
    const kind = `${one.rows}, ${one.first ? 'first' : 'later'}`
    kinds.set(kind, [...(kinds.get(kind) ?? []), one])
  }
  const middle = (of: readonly Opened[], what: 'ms' | 'page' | 'others' | 'kb') => pick(of.map((one) => one[what]), 0.5)
  return Object.fromEntries([...kinds].map(([kind, of]) => [kind, { ms: middle(of, 'ms'), all: of.map(({ ms }) => ms).join(' '), pageMs: middle(of, 'page'), othersMs: middle(of, 'others'), kb: middle(of, 'kb') }]))
}

/** Opens the long session from the sidebar, until its last row shows. */
async function openLong(page: Page): Promise<number> {
  await page.getByRole('button', { name: /^Move every module/ }).first().waitFor()
  await page.waitForTimeout(1_500)
  return page.evaluate(async () => {
    const at = performance.now()
    Array.from(document.querySelectorAll<HTMLElement>('nav button')).find((one) => one.innerText.includes('Move every module'))!.click()
    while (!document.querySelector('[role=log]')?.textContent?.includes('Module 150 uses')) await new Promise(requestAnimationFrame)
    return performance.now() - at
  })
}

const starts: number[] = []
const opens: number[] = []
for (let i = 1; i < RUNS; i++) {
  const { page, usable, close } = await launch(fake.at('long'))
  starts.push(usable)
  opens.push(await openLong(page))
  await close()
}

/** Watches frames, long tasks and keystrokes in the page while `act` runs. */
async function watch(page: Page, act: () => Promise<unknown>) {
  await page.evaluate(() => {
    const seen = { frames: [] as number[], long: [] as number[], keys: [] as number[], on: true }
    Object.assign(window, { perf: seen })
    let before = performance.now()
    const frame = (now: number) => {
      seen.frames.push(now - before)
      before = now
      if (seen.on) requestAnimationFrame(frame)
    }
    requestAnimationFrame(frame)
    new PerformanceObserver((list) => list.getEntries().forEach(({ duration }) => seen.long.push(duration))).observe({ type: 'longtask' })
    // From the key press to the frame after the one that shows it.
    window.addEventListener('keydown', ({ timeStamp }) => requestAnimationFrame(() => setTimeout(() => seen.keys.push(performance.now() - timeStamp))), true)
  })
  await act()
  const { frames, long, keys } = await page.evaluate(() => {
    const { perf } = window as unknown as { perf: { frames: number[]; long: number[]; keys: number[]; on: boolean } }
    perf.on = false
    return perf
  })
  const shown = frames.slice(2)
  return {
    frames: shown.length,
    frameMs: { p50: round(pick(shown, 0.5)), p95: round(pick(shown, 0.95)), p99: round(pick(shown, 0.99)), worst: round(Math.max(...shown)) },
    over50ms: shown.filter((ms) => ms > 50).length,
    longTasks: { count: long.length, worst: round(Math.max(0, ...long)) },
    ...(keys.length && { keyMs: { p50: round(pick(keys, 0.5)), p95: round(pick(keys, 0.95)), worst: round(Math.max(...keys)) } }),
  }
}

const { page, usable, close, app } = await launch(fake.at('long'))
starts.push(usable)
const traces = await keepSlow(app, page, 'perf')
opens.push(await openLong(page))
const box = page.locator('main textarea:not([inert] *)')
const idle = await watch(page, () => page.waitForTimeout(3_000))
const scroll = await watch(page, async () => {
  await page.getByRole('log').hover()
  for (let i = 0; i < 60; i++) {
    await page.mouse.wheel(0, i < 40 ? -900 : 1350)
    await page.waitForTimeout(40)
  }
})
await box.fill('stream')
await box.press('Enter')
await page.getByRole('heading', { name: 'Part 1', exact: true }).waitFor()
const streaming = await watch(page, async () => {
  await box.pressSequentially('The person types while the agent writes a long answer. '.repeat(2), { delay: 60, timeout: 40_000 })
})
const drawn = await page.evaluate(() => document.querySelectorAll('[role=log] [data-index]').length)
const memory = await app.evaluate(({ app }) => Object.fromEntries(app.getAppMetrics().map(({ type, name, memory }) => [name ?? type, Math.round(memory.workingSetSize / 1024)])))
const slow = await traces.done()
await close()
const real = host ? table(await openOnEngine(host, fake, 6)) : undefined
await fake.close()

const result = {
  at: new Date().toISOString(),
  computer: { cpu: cpus()[0]?.model, busy, load: round(loadavg()[0]!), screen: process.env.DISPLAY && process.platform === 'linux' ? 'may be virtual, drawn by the processor' : 'real' },
  coldStartMs: { p50: round(pick(starts, 0.5)), all: starts.map(round) },
  openLongSessionMs: { p50: round(pick(opens, 0.5)), all: opens.map(round) },
  realEngine: real ?? 'No engine: set NEXUS_HOST_BINARY',
  rowsInPage: drawn,
  idle,
  scroll,
  streaming,
  slow,
  memoryMb: memory,
}
await mkdir('out', { recursive: true })
await writeFile('out/perf.json', JSON.stringify(result, null, 2))
console.log(JSON.stringify(result, null, 2))

const measures: Measure[] = [
  { name: 'start', value: result.coldStartMs.p50, noise: 400, unit: 'ms' },
  { name: 'open a long session', value: result.openLongSessionMs.p50, noise: 150, unit: 'ms' },
  ...Object.entries(real ?? {}).flatMap(([kind, { ms, pageMs }]): Measure[] => [
    { name: `open ${kind}, on a real engine`, value: ms, noise: 100, unit: 'ms' },
    { name: `open ${kind}, processor time of the page`, value: pageMs, noise: 100, unit: 'ms' },
  ]),
  { name: 'frame while scrolling, p95', value: scroll.frameMs.p95, noise: 20, unit: 'ms' },
  { name: 'frame while streaming, p95', value: streaming.frameMs.p95, noise: 20, unit: 'ms' },
  { name: 'key while streaming, p95', value: streaming.keyMs?.p95 ?? 0, noise: 20, unit: 'ms' },
  { name: 'memory of all processes', value: Object.values(memory).reduce((sum, mb) => sum + mb, 0), noise: 100, unit: 'MB' },
]
process.exit(await judge())

async function judge(): Promise<number> {
  if (busy) {
    console.log(`Not judged. ${busy}`)
    return 0
  }
  if (process.argv[2] === 'save') {
    await mkdir('node_modules/.cache', { recursive: true })
    await writeFile(BASE, JSON.stringify({ at: result.at, computer: computer(), values: Object.fromEntries(measures.map(({ name, value }) => [name, value])) } satisfies Baseline, null, 2))
    console.log('Saved. `npm run perf` compares with this from now on.')
    return 0
  }
  const base = await readFile(BASE, 'utf8').then((text) => JSON.parse(text) as Baseline, () => undefined)
  if (base?.computer !== computer()) {
    console.log('Not judged: this computer has no saved run. On a commit you trust: npm run perf save')
    return 0
  }
  const worse = slower(base, measures)
  console.log(worse.length ? `Slower than on ${base.at.slice(0, 10)}:\n${worse.join('\n')}` : `As fast as on ${base.at.slice(0, 10)}.`)
  return worse.length ? 1 : 0
}
