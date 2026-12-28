import { mkdir, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import type { Page } from 'playwright-core'
import { openBrowser } from '../browser'
import { startFake } from '../fake/server'
import { buildPage } from '../page'
import { at } from './first-run'

// `npm run shots film <name>` records what moves as a strip of twelve frames: out/film/<name>.<theme>.png. No name
// takes them all. The page's animations are slowed to a crawl while the thing is pressed, then stopped and set to
// each moment in turn, so the frames are exact however busy the computer is. Motion that a script drives frame by
// frame is not an animation and does not show in the times. FILM_OUT writes somewhere else.

type Film = {
  world?: string
  path: string
  ready(page: Page): Promise<unknown>
  /** The press that starts the motion. */
  go(page: Page): Promise<unknown>
  /** What of the window to keep. */
  crop: { x: number; y: number; width: number; height: number }
}

const session = (page: Page) => page.getByText('All 48 tests pass.').waitFor()
/** A message typed while a turn runs: Enter puts it in line. */
const waiting = async (page: Page, text: string) => {
  await page.getByRole('button', { name: 'Stop', exact: true }).waitFor()
  await page.locator('main textarea:not([inert] *)').fill(text)
}
const row = (page: Page) => page.getByRole('button', { name: /Fix the login redirect/ }).first()
/** Lets the held answer through. */
let release = () => {}
const steps = { path: '/', crop: { x: 240, y: 40, width: 800, height: 720 } }
const full = { x: 0, y: 0, width: 1280, height: 800 }

const search = (page: Page) => page.getByRole('combobox', { name: 'Search models' })
const models = async (page: Page) => (await page.keyboard.press('ControlOrMeta+/'), await page.getByRole('option', { name: /Fable/ }).first().waitFor())

/** Settings was open once: its parts are there from then on. */
const settingsRead = async (page: Page) => {
  await page.keyboard.press('ControlOrMeta+,')
  await page.getByText('Back to app').waitFor()
  await page.waitForTimeout(800)
  await page.getByText('Back to app').click()
  await page.waitForTimeout(600)
}

const films: Record<string, Film> = {
  'picker-open': {
    world: 'accounts-four',
    path: '/session/cs_plan',
    ready: async (page) => {
      // Its part and the lists are read once before: this is how it opens from then on.
      await page.locator('main').getByRole('button', { name: /Opus/ }).last().waitFor()
      await models(page)
      await page.keyboard.press('Escape')
      await search(page).waitFor({ state: 'detached' })
    },
    go: (page) => page.keyboard.press('ControlOrMeta+/'),
    crop: { x: 540, y: 250, width: 740, height: 550 },
  },
  'picker-account': {
    world: 'accounts-four',
    path: '/session/cs_plan',
    ready: async (page) => {
      await page.locator('main').getByRole('button', { name: /Opus/ }).last().waitFor()
      await models(page)
    },
    go: (page) => page.getByRole('tab', { name: /personal\.dev · Claude Pro/ }).click(),
    crop: { x: 540, y: 250, width: 740, height: 550 },
  },
  // Into Settings and back: the list and the page as one move.
  'settings-in': { path: '/session/cs_login', ready: async (page) => (await session(page), await settingsRead(page)), go: (page) => page.keyboard.press('ControlOrMeta+,'), crop: full },
  'settings-out': { path: '/session/cs_login', ready: async (page) => (await session(page), await settingsRead(page), await page.keyboard.press('ControlOrMeta+,'), await page.getByText('Back to app').waitFor()), go: (page) => page.getByText('Back to app').click(), crop: full },
  'settings-from-start': { path: '/', ready: settingsRead, go: (page) => page.keyboard.press('ControlOrMeta+,'), crop: full },
  // From one of the first steps to the next: the mark stays, and the card grows to the new size.
  'step-github': { ...steps, ready: (page) => at(page, 'plan', 'Connect your subscriptions'), go: (page) => page.getByRole('button', { name: 'Continue' }).click() },
  'step-start': { ...steps, ready: (page) => at(page, 'github', 'Connect GitHub'), go: (page) => page.getByRole('button', { name: 'Skip' }).click() },
  'step-back': { ...steps, ready: (page) => at(page, 'project', 'Choose a project'), go: (page) => page.getByRole('button', { name: 'Back' }).click() },
  // Send on New session: the box goes to the foot of the session, and the words from it to their place.
  start: {
    path: '/',
    ready: async (page) => {
      // The server takes longer than the motion.
      await page.routeWebSocket(/\/(v1\/core|engine)$/, (socket) => {
        const server = socket.connectToServer()
        socket.onMessage((message) => (JSON.parse(String(message)) as { call?: string }).call === 'createSession' || server.send(message))
        server.onMessage((message) => socket.send(message))
      })
      await page.reload()
      await page.locator('html[data-ready]').waitFor()
      await page.getByRole('button', { name: /Opus/ }).first().waitFor()
      await page.waitForTimeout(1500)
      await page.getByRole('textbox').fill('Add a dark theme to the settings page')
    },
    go: (page) => page.getByRole('textbox').press('Enter'),
    crop: full,
  },
  menu: {
    world: 'channels',
    path: '/',
    ready: (page) => row(page).waitFor(),
    go: (page) => row(page).click({ button: 'right' }),
    crop: { x: 0, y: 200, width: 640, height: 600 },
  },
  picker: {
    path: '/session/cs_login',
    ready: session,
    go: (page) => page.keyboard.press('ControlOrMeta+/'),
    crop: { x: 300, y: 200, width: 700, height: 600 },
  },
  // Send becomes Stop, and the first waiting message comes out from behind the message box.
  queue: { path: '/session/cs_dark', ready: (page) => waiting(page, 'Also change the icons'), go: (page) => page.keyboard.press('Control+Enter'), crop: { x: 400, y: 560, width: 860, height: 240 } },
  'queue-move': {
    path: '/session/cs_dark',
    ready: async (page) => {
      for (const text of ['Also change the icons', 'Then run the tests']) {
        await waiting(page, text)
        await page.keyboard.press('Control+Enter')
        await page.getByRole('list', { name: 'Queued messages' }).getByText(text).waitFor()
      }
      // The keyboard is on the row before it moves it.
      await page.getByRole('button', { name: /^Move “Then run/ }).focus()
      await page.waitForTimeout(300)
    },
    go: (page) => page.getByRole('button', { name: /^Move “Then run/ }).press('Alt+ArrowUp'),
    crop: { x: 400, y: 560, width: 860, height: 240 },
  },
  tabs: {
    path: '/session/cs_login',
    ready: async (page) => {
      await session(page)
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('tab', { name: 'Files', exact: true }).click()
      await page.waitForTimeout(600)
    },
    go: (page) => page.getByRole('tab', { name: 'Changes' }).click(),
    crop: { x: 640, y: 0, width: 640, height: 400 },
  },
  fold: {
    path: '/session/cs_login',
    ready: (page) => page.getByRole('button', { name: /^Explored/ }).waitFor(),
    go: (page) => page.getByRole('button', { name: /^Explored/ }).click(),
    crop: { x: 240, y: 0, width: 840, height: 640 },
  },
  // A question comes over the page.
  dialog: {
    path: '/settings?section=keys',
    ready: (page) => page.getByRole('button', { name: /^Revoke/ }).first().waitFor(),
    go: (page) => page.getByRole('button', { name: /^Revoke/ }).first().click(),
    crop: { x: 320, y: 180, width: 640, height: 440 },
  },
  // From one page of Settings to the next.
  settings: {
    path: '/settings?section=appearance',
    ready: (page) => page.getByRole('heading', { name: 'Appearance' }).first().waitFor(),
    go: (page) => page.getByRole('button', { name: 'Notifications', exact: true }).click(),
    crop: full,
  },
  // Gray lines become what they stood for. Gateway's answer is held until the film starts.
  loading: {
    path: '/settings?section=appearance',
    ready: async (page) => {
      await page.route((url) => url.pathname.endsWith('/v1/orgs/members'), (route) => new Promise<void>((done) => (release = () => done(route.continue()))))
      await page.getByRole('radio', { name: 'Acme' }).click()
      await page.getByRole('button', { name: 'People', exact: true }).click()
      await page.getByRole('status', { name: /^Loading/ }).first().waitFor()
    },
    go: async (page) => {
      release()
      await page.getByRole('status', { name: /^Loading/ }).first().waitFor({ state: 'detached' })
    },
    crop: full,
  },
  sheet: {
    path: '/settings?section=connections',
    ready: (page) => page.getByRole('button', { name: 'GitHub', exact: true }).waitFor(),
    go: (page) => page.getByRole('button', { name: 'GitHub', exact: true }).click(),
    crop: full,
  },
  sidebar: {
    path: '/session/cs_login',
    ready: session,
    go: (page) => page.keyboard.press('ControlOrMeta+B'),
    crop: full,
  },
  pane: {
    path: '/session/cs_login',
    ready: session,
    go: (page) => page.getByRole('button', { name: 'Show the side pane' }).click(),
    crop: full,
  },
  'pane-close': {
    path: '/session/cs_login',
    ready: async (page) => {
      await session(page)
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.waitForTimeout(800)
    },
    go: (page) => page.getByRole('button', { name: 'Hide the side pane' }).click(),
    crop: full,
  },
}

const FRAMES = 12
const RATE = 0.02

const asked = process.argv.slice(3)
const names = asked.length ? asked : Object.keys(films)
const unknown = names.filter((name) => !films[name])
if (unknown.length) throw new Error(`No film "${unknown.join(' ')}". There are: ${Object.keys(films).join(', ')}.`)

const out = resolve(process.env.FILM_OUT ?? join(import.meta.dirname, '..', '..', 'out', 'film'))
await mkdir(out, { recursive: true })
const page = await buildPage()
const fake = await startFake({ page: page.folder })
const browser = await openBrowser()
const problems: string[] = []

for (const name of names) {
  const film = films[name]!
  for (const theme of ['light', 'dark'] as const) {
    const context = await browser.newContext({
      deviceScaleFactor: 1,
      reducedMotion: 'no-preference',
      colorScheme: theme,
      viewport: { width: 1280, height: 800 },
    })
    const tab = await context.newPage()
    tab.setDefaultTimeout(15_000)
    try {
      await tab.goto(`${fake.origin}/?world=${film.world ?? 'default'}#${film.path}`)
      await tab.locator('html[data-ready]').waitFor({ timeout: 45_000 })
      await film.ready(tab)
      await tab.evaluate(() => document.fonts.ready)
      await tab.waitForTimeout(800)
      const before = await tab.screenshot({ clip: film.crop })
      // Spinners go round for ever: only what the press starts is filmed.
      await tab.evaluate(() => Object.assign(window, { filmed: new Set(document.getAnimations()) }))
      const devtools = await context.newCDPSession(tab)
      await devtools.send('Animation.enable')
      await devtools.send('Animation.setPlaybackRate', { playbackRate: RATE })
      await film.go(tab)
      await tab.waitForTimeout(120)
      const length = await tab.evaluate(() => {
        const seen = (window as unknown as { filmed: Set<Animation> }).filmed
        const fresh = document
          .getAnimations()
          .filter((one) => !seen.has(one) && Number.isFinite(Number(one.effect?.getComputedTiming().endTime)))
        for (const one of fresh) one.pause()
        Object.assign(window, { filmed: fresh })
        return Math.max(0, ...fresh.map((one) => Number(one.effect!.getComputedTiming().endTime)))
      })
      const frames: { at: string; picture: string }[] = [{ at: 'before', picture: before.toString('base64') }]
      for (let i = 0; i < FRAMES; i++) {
        // With nothing to set, the frames are taken as time goes by, which at this rate is what a script does alone.
        const at = (length * i) / (FRAMES - 1)
        if (length)
          await tab.evaluate(
            (at) => (window as unknown as { filmed: Animation[] }).filmed.forEach((one) => (one.currentTime = at)),
            at,
          )
        else await tab.waitForTimeout(25)
        frames.push({
          at: length ? `${Math.round(at)} ms` : `+${i} (no CSS animation)`,
          picture: (await tab.screenshot({ clip: film.crop })).toString('base64'),
        })
      }
      const sheet = await context.newPage()
      const wide = Math.min(film.crop.width, 640)
      await sheet.setViewportSize({ width: wide * 4 + 50, height: 400 })
      await sheet.setContent(
        `<body style="margin:0;padding:10px;background:#f0a;display:grid;grid-template-columns:repeat(4,${wide}px);gap:10px;font:13px monospace">${frames
          .map(
            (f) =>
              `<figure style="margin:0;background:#fff;color:#000">${name} ${f.at}<img style="display:block;width:${wide}px" src="data:image/png;base64,${f.picture}"></figure>`,
          )
          .join('')}</body>`,
      )
      await writeFile(join(out, `${name}.${theme}.png`), await sheet.screenshot({ fullPage: true }))
      console.log(`${name} ${theme}: ${Math.round(length)} ms`)
    } catch (error) {
      problems.push(`${name} ${theme}: ${String(error).split('\n')[0]}`)
    }
    await context.close()
  }
}

await Promise.all([browser.close(), fake.close(), page.remove()])
if (problems.length) {
  console.error(`\n${problems.join('\n')}`)
  process.exitCode = 1
}
