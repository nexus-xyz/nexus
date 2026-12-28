import { mkdir, readdir, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import type { BrowserContext } from 'playwright-core'
import { openBrowser } from '../browser'
import { startFake } from '../fake/server'
import { buildPage } from '../page'
import type { Shots } from './shots'

// `npm run shots` takes every picture, light and dark. `npm run shots session` takes those of dev/shots/session.ts,
// `npm run shots session/permission` one. They go to out/shots/<feature>/<state>.<theme>.png. An error in the page
// fails the run, and what it shows then is <state>.failed.<theme>.png: nobody takes it for the state. `SCALE=2` takes them twice as sharp, for a hard look.

const asked = process.argv.slice(2)
// The film strips are their own run (film.ts).
if (asked[0] === 'film') {
  await import('./film')
  process.exit(process.exitCode ?? 0)
}
const here = import.meta.dirname
const out = join(here, '..', '..', 'out', 'shots')

const features = (await readdir(here)).filter((file) => file.endsWith('.ts') && !['run.ts', 'shots.ts', 'film.ts'].includes(file)).map((file) => file.slice(0, -3))
const jobs: { name: string; shot: Shots[string] }[] = []
for (const feature of features) {
  const shots = ((await import(pathToFileURL(join(here, `${feature}.ts`)).href)) as { default: Shots }).default
  for (const [state, shot] of Object.entries(shots)) {
    const name = `${feature}/${state}`
    if (asked.length === 0 || asked.some((one) => one === feature || one === name)) jobs.push({ name, shot })
  }
}
// A name that is nothing is a mistake also beside ones that are something: nobody would miss its picture.
const unknown = asked.filter((one) => !jobs.some(({ name }) => name === one || name.startsWith(`${one}/`)))
if (jobs.length === 0 || unknown.length) throw new Error(`No shots for "${unknown.join(' ')}". There are: ${features.join(', ')}.`)

const page = await buildPage()
const fake = await startFake({ page: page.folder })
const origin = `${fake.origin}/`
const browser = await openBrowser()
const failed: string[] = []

async function take(context: BrowserContext, { name, shot }: (typeof jobs)[number]) {
  const { world = 'default', path = '/', size = [1280, 800], settings, run, refused, search = '', alone } = shot
  const page = await context.newPage()
  page.setDefaultTimeout(12_000)
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(String(error)))
  page.on('console', (message) => message.type() === 'error' && !(refused && message.text().includes(refused)) && !(world === 'signed-out' && message.text().includes('401')) && errors.push(message.text()))
  if (alone) {
    const heard = (url: string) => /\/v1\//.test(url) && !url.endsWith('/v1/client-notices') && errors.push(`Asked Nexus without an account: ${url}`)
    page.on('request', (request) => heard(request.url()))
    page.on('websocket', (socket) => heard(socket.url()))
  }
  await mkdir(join(out, name, '..'), { recursive: true })
  // Nor is one of an earlier run taken for this one's.
  for (const theme of ['light', 'dark']) for (const kind of ['', '.failed']) await rm(join(out, `${name}${kind}.${theme}.png`), { force: true })
  // The one before it may have pulled the cable, and the context is the same.
  await page.context().setOffline(false)
  try {
    // A state starts from nothing: the one before it used the same storage.
    await page.addInitScript((value) => {
      if (window.origin === 'null') return // a sandboxed frame has no storage
      // A state that reloads its page as a person does says so.
      if (sessionStorage.getItem('keeps')) return sessionStorage.removeItem('keeps')
      localStorage.clear()
      if (value) localStorage.setItem('nexus.settings', value)
    }, settings && JSON.stringify(settings))
    await page.setViewportSize({ width: size[0], height: size[1] })
    await page.goto(`${origin}?world=${world}${search}#${path}`, { timeout: 30_000 })
    await page.locator('html[data-ready]').waitFor({ timeout: 30_000 })
    await run?.(page)
    // No picture of loading lines in Settings: its title is on screen long before what it reads.
    if (path.startsWith('/settings')) await page.waitForFunction(() => !document.querySelector('[role="status"][aria-label^="Loading"]'), undefined, { timeout: 8_000 })
    await page.evaluate(() => document.fonts.ready)
    // Colours come from a worker, after the text. Until then the code's colour is `inherit`.
    await page.waitForFunction(() => Array.from(document.querySelectorAll('[data-streamdown="code-block-body"]:not([inert] *)')).every((code) => /--sdm-c:\s*#/.test(code.innerHTML)), undefined, { timeout: 5_000 })
  } catch (error) {
    errors.push(String(error).split('\n').slice(0, 4).join(' '))
  }
  const kind = errors.length ? '.failed' : ''
  // One load gives both: the app follows the system's theme while it runs.
  let waiting = 0
  for (const theme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: theme, reducedMotion: 'reduce' })
    await page.waitForTimeout(150)
    // The pictures on cards are made again for the other theme, once the page has seen it. A state that shows them waiting stays as it is.
    if (theme === 'dark' && !waiting && (await page.locator('[data-cover]').count()))
      for (let n = 0; n < 2; n++) {
        await page.waitForTimeout(300)
        await page.waitForFunction(() => !document.querySelector('[data-cover="waits"], [data-cover="old"]'), undefined, { timeout: 8_000 }).catch(() => errors.push('A card waits for its picture in dark'))
        await page.waitForTimeout(200)
      }
    if (theme === 'light') waiting = await page.locator('[data-cover="waits"]').count()
    await writeFile(join(out, `${name}${kind}.${theme}.png`), await page.screenshot({ timeout: 90_000 }))
  }
  // A see-through button counts as visible for Playwright, and nobody can find it in the picture either.
  const unseen = await page.evaluate(() =>
    Array.from(document.querySelectorAll<HTMLElement>('button, a[href], input, textarea'))
      .filter((one) => one.getAnimations().some((each: Animation) => (each as CSSAnimation).animationName === 'leave'))
      .map((one) => one.getAttribute('aria-label') ?? one.textContent),
  )
  if (unseen.length) errors.push(`Faded out for good: ${unseen.join(', ')}`)
  await page.close()
  // Said at once too: a run that is cut off at its time limit has then named it.
  console.log(errors.length ? `✗ ${name}` : name)
  if (errors.length) failed.push(`${name}: ${[...new Set(errors)].join(' | ')}`)
}

// A few at a time: this may run next to other work. A worker keeps its context, and so the app's files in the cache.
const queue = [...jobs]
const worker = async () => {
  const context = await browser.newContext({ deviceScaleFactor: Number(process.env.SCALE ?? 1), reducedMotion: 'reduce' })
  for (let job = queue.shift(); job; job = queue.shift()) await take(context, job)
}
await Promise.all([worker(), worker(), worker(), worker()])
await Promise.all([browser.close(), fake.close(), page.remove()])
if (failed.length) console.error(`\n${failed.length} failed:\n${failed.join('\n')}`)
process.exit(failed.length ? 1 : 0)
