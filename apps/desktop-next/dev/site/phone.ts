import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { type BrowserContext, chromium, type Page } from 'playwright-core'
import { build } from 'vite'
import { startFake } from '../fake/server'
import { startSite } from './server'

// `npm run phone`: how long a slow phone needs until somebody can type on the website's page: 390 px wide, the processor
// 4 times slower than a usual machine of GitHub's (`USUAL`), a line with 40 ms and 10 Mbit/s. One browser profile that
// is kept, as on a phone: visit 1 has nothing, 2 has the files, and from 3 on the browser also has what it compiled. A
// small account and one of months, each at the start page and in a session. Red when a second visit needs more than
// `GOAL`. `npm run phone trace`: one round of a readable build with a trace of the last visit in out/phone, for
// DevTools. Take numbers from GitHub: a computer that others work on changes its speed during a visit too.

/** The second visit, in ms. */
const GOAL = 2_500
/** How long `WORK` takes on the machine that the phone is 4 times slower than, in ms. GitHub's machines differ by a third,
 *  and from one minute to the next, so each visit is slowed by what the machine does then: the same phone everywhere. */
const USUAL = 40
const WORK = `(() => {
  const once = () => {
    const began = performance.now()
    const rows = Array.from({ length: 4000 }, (_, n) => ({ id: 'row' + (n * 7919) % 4000, n }))
    rows.sort((a, b) => (a.id < b.id ? -1 : 1))
    const list = document.createElement('div')
    list.innerHTML = JSON.parse(JSON.stringify(rows)).map((row) => '<p class="a"><span>' + row.id + '</span><b>' + row.n + '</b></p>').join('')
    document.body.append(list)
    list.getBoundingClientRect()
    list.remove()
    return performance.now() - began
  }
  for (let n = 0; n < 5; n++) once()
  return Array.from({ length: 9 }, once).sort((a, b) => a - b)[4]
})()`
const OUT = resolve('out/phone')
const WORLDS = { default: 'cs_docs', heavy: 'cs_c1' }
const VISITS = 3
const ROUNDS = 3
const tracing = process.argv.includes('trace')
const box = (page: Page) => page.locator('main textarea[data-composer]:not([inert] *)').first()

await mkdir(OUT, { recursive: true })
await build({ configFile: 'vite.site.config.ts', logLevel: 'error', ...(tracing && { build: { minify: false } }) })
const fake = await startFake()

/** What the page itself saw. */
const WATCH = `(() => {
  const tasks = (window.longTasks = [])
  new PerformanceObserver((list) => { for (const one of list.getEntries()) tasks.push([Math.round(one.startTime), Math.round(one.duration)]) }).observe({ type: 'longtask', buffered: true })
  const look = () => {
    const box = document.querySelector('main textarea[data-composer]')
    if (box && box.getClientRects().length) window.boxAt = Math.round(performance.now())
    else requestAnimationFrame(look)
  }
  requestAnimationFrame(look)
})()`

interface Visit { usable: number; box: number; paint: number; tasks: [number, number][]; kb: number; work: number }
async function visit(context: BrowserContext, address: string, traced?: string): Promise<Visit> {
  const page = await context.newPage()
  await page.addInitScript(WATCH)
  const wire = await context.newCDPSession(page)
  const work = await page.evaluate<number>(WORK)
  await wire.send('Emulation.setCPUThrottlingRate', { rate: Math.max(1, (4 * USUAL) / work) })
  await wire.send('Network.enable')
  await wire.send('Network.emulateNetworkConditions', { offline: false, latency: 40, downloadThroughput: 10e6 / 8, uploadThroughput: 10e6 / 8 })
  let bytes = 0
  wire.on('Network.dataReceived', ({ encodedDataLength }) => (bytes += encodedDataLength))
  const events: object[] = []
  if (traced) {
    wire.on('Tracing.dataCollected', ({ value }) => void events.push(...(value as object[])))
    await wire.send('Tracing.start', { transferMode: 'ReportEvents', traceConfig: { includedCategories: ['devtools.timeline', 'v8', 'disabled-by-default-v8.compile', 'disabled-by-default-v8.cpu_profiler', 'blink.user_timing', '__metadata'], excludedCategories: ['*'] } })
  }
  const began = performance.now()
  await page.goto(address, { waitUntil: 'commit' })
  await box(page).waitFor({ timeout: 40_000 }).catch(async (error: Error) => {
    await page.screenshot({ path: join(OUT, 'failed.png') })
    throw error
  })
  // It takes a letter: it is alive, and not only drawn.
  for (;;) {
    await box(page).press('a')
    if ((await box(page).inputValue()).includes('a')) break
  }
  const usable = performance.now() - began
  await page.waitForTimeout(1_500)
  const seen = await page.evaluate<{ box: number; paint: number; tasks: [number, number][] }>(`({ box: window.boxAt, paint: Math.round(performance.getEntriesByName('first-contentful-paint')[0]?.startTime ?? 0), tasks: window.longTasks })`)
  if (traced) {
    const ended = new Promise<void>((done) => wire.once('Tracing.tracingComplete', () => done()))
    await wire.send('Tracing.end')
    await ended
    await writeFile(join(OUT, `${traced}.trace.json`), JSON.stringify({ traceEvents: events }))
  }
  await box(page).fill('')
  await page.waitForTimeout(500)
  await page.close()
  return { usable, ...seen, kb: bytes / 1000, work }
}

const report: Record<string, Visit[][]> = {}
let slow = false
for (const [world, session] of Object.entries(WORLDS)) {
  const site = await startSite({ fake, files: resolve('out/site'), world })
  for (const [place, path] of [['home', '/app/acme'], ['session', `/app/acme/sessions/${session}`]] as const) {
    const name = `${world} ${place}`
    const rounds: Visit[][] = (report[name] = [])
    for (let round = 0; round < (tracing ? 1 : ROUNDS); round++) {
      const profile = await mkdtemp(join(tmpdir(), 'phone-'))
      const context = await chromium.launchPersistentContext(profile, { channel: 'chromium', viewport: { width: 390, height: 844 }, deviceScaleFactor: 3, isMobile: true, hasTouch: true })
      // Signed in, and the app was never opened.
      await context.request.post(`${site.origin}/app/sign-in`, { data: 'who=sam', headers: { 'content-type': 'application/x-www-form-urlencoded' }, maxRedirects: 0 })
      const visits: Visit[] = []
      for (let n = 1; n <= VISITS; n++) visits.push(await visit(context, site.origin + path, tracing && n === VISITS ? name.replace(' ', '-') : undefined))
      rounds.push(visits)
      await context.close()
      await rm(profile, { recursive: true, force: true })
    }
    for (let n = 0; n < VISITS; n++) {
      const all = rounds.map((one) => one[n]!).sort((a, b) => a.usable - b.usable)
      const one = all[Math.floor(all.length / 2)]!
      const over = !tracing && n === 1 && one.usable > GOAL
      slow ||= over
      console.log(`${over ? '✗' : '·'} ${name}, visit ${n + 1}: ${(one.usable / 1000).toFixed(2)} s until it can be used (message box ${one.box}, first words ${one.paint} ms), ${one.kb.toFixed(0)} KB, slowed ${((4 * USUAL) / one.work).toFixed(1)} times, held up ${one.tasks.map(([at, ms]) => `${at}+${ms}`).join(' ')}`)
    }
  }
  await site.close()
}
await writeFile(join(OUT, `${tracing ? 'traced' : 'visits'}.json`), JSON.stringify(report))
await fake.close()
if (slow) console.error(`A second visit needs more than ${GOAL / 1000} s.`)
process.exit(slow ? 1 : 0)
