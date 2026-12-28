import { mkdir, writeFile } from 'node:fs/promises'
import { loadavg } from 'node:os'
import type { Page } from 'playwright-core'
import type { Api, CallArgs, Method } from '../src/shared/contract'
import { MANY } from './fake/worlds/busy'
import { startFake } from './fake/server'
import { startSite } from './desktop/site'
import { launch, needScreen } from './launch'

// `npm run memory [minutes]` (after `npm run build`): the same round of work again and again, and what is left in memory
// after each. A round opens and scrolls a dozen sessions, reads a very long one, streams a long answer, and opens and
// closes terminals, side-pane tools and Browser tabs. A round leaves nothing behind that the next one adds to, so a
// number that climbs from round to round is a leak. It counts objects after a garbage collection, so load does not
// change it. A few minutes show a leak of a session or a tab; `npm run memory 60` shows a slow one. The numbers go to
// out/memory.json.

needScreen()
const minutes = Number(process.argv[2] ?? 4)
const fake = await startFake()
const site = await startSite()
const { page, close, app } = await launch(fake.at('busy'))
page.setDefaultTimeout(30_000)
const cdp = await app.context().newCDPSession(page)
await cdp.send('Performance.enable')
const errors: string[] = []
page.on('pageerror', (error) => errors.push(String(error)))

interface Left {
  round: number
  heapMb: number
  nodes: number
  listeners: number
  /** Websites that are still open. */
  contents: number
  /** Working set by process, in MB. The system decides when to take it back, so it says less than the heap. */
  processes: Record<string, number>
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
    processes: Object.fromEntries(app.getAppMetrics().map(({ type, name, pid, memory }) => [`${name ?? type}${type === 'Tab' ? ` ${pid}` : ''}`, Math.round(memory.workingSetSize / 1024)])),
  }))
  return { round, heapMb: Math.round(of('JSHeapUsedSize') / 1e5) / 10, nodes: of('Nodes'), listeners: of('JSEventListeners'), ...main }
}

const open = async (session: string, words: string) => {
  await page.evaluate((id) => void (location.hash = `/session/${id}`), session)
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

async function round(at: number) {
  for (const [i, id] of MANY.entries()) {
    await open(id, `Step 60 of work ${i + 1} is done.`)
    await scroll(6)
  }
  await open('cs_long', 'Module 150 uses')
  await scroll(30)
  // A long answer, in another session each time.
  const work = at % MANY.length
  await open(MANY[work]!, at < MANY.length ? `Step 60 of work ${work + 1} is done.` : 'Part 60')
  const box = page.locator('main textarea:not([inert] *)')
  await box.fill('stream')
  await box.press('Enter')
  await page.getByRole('log').getByRole('heading', { name: 'Part 60', exact: true }).last().waitFor({ timeout: 180_000 })
  // Terminals, and tools of the side pane.
  await open('cs_bench', 'Done. The redirect keeps')
  if (at === 0) await page.getByRole('button', { name: 'Show the side pane' }).click()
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
  await page.keyboard.press('Control+Shift+D')
  await page.waitForTimeout(400)
  // Browser tabs.
  for (let i = 0; i < 4; i++) await call(page, 'app.web.open', { session: 'cs_bench', address: `${site.url}/next`, newTab: true })
  await page.waitForTimeout(600)
  const state = (await call(page, 'app.web.watch', { session: 'cs_bench', on: true }))
  for (const { id } of state?.tabs ?? []) await call(page, 'app.web.close', { session: 'cs_bench', tab: id })
  // The palette, and Settings.
  // A Browser tab may have had the keys.
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]?.webContents.focus())
  await box.click()
  await page.keyboard.press('Control+K')
  await page.getByRole('dialog').first().waitFor()
  await page.keyboard.press('Escape')
  await page.evaluate(() => void (location.hash = '/settings'))
  await page.waitForTimeout(300)
}

const seen: Left[] = []
const end = Date.now() + minutes * 60_000
for (let at = 0; at < 4 || Date.now() < end; at++) {
  try {
    await round(at)
  } catch (error) {
    await mkdir('out', { recursive: true })
    await page.screenshot({ path: 'out/memory.png' })
    throw error
  }
  // The same place each time: the state of the view must not count.
  await page.evaluate(() => void (location.hash = '/'))
  await page.waitForTimeout(500)
  seen.push(await left(at + 1))
  console.log(JSON.stringify(seen.at(-1)))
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
const result = { at: new Date().toISOString(), minutes, load: loadavg()[0], perRound: { heapMb: climb((s) => s.heapMb), nodes: climb((s) => s.nodes), listeners: climb((s) => s.listeners) }, first: seen[0], start: seen[Math.min(2, seen.length - 2)], end: seen.at(-1), errors: [...new Set(errors)], rounds: seen }
await mkdir('out', { recursive: true })
await writeFile('out/memory.json', JSON.stringify(result, null, 2))
console.log(JSON.stringify({ ...result, rounds: seen.length }, null, 2))
process.exit(0)
