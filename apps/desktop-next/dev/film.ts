import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { Locator, Page } from 'playwright-core'
import { openBrowser } from './browser'
import { startFake } from './fake/server'
import { buildPage } from './page'

// `npm run film [words]`: the frames in between, where a jump shows. It plays one motion of the gallery, holds it, and
// sets its clock to each time itself, so a busy computer gives the same frames. One strip for each, light over dark, to
// out/film/<name>.png. `was`: caught in the middle of the motion before it, as a quick person does.

/** ms after the press. */
const TIMES = [0, 15, 30, 50, 90, 130, 180, 240, 330]

interface Film {
  /** In a pane: the state before, then the press. */
  before?(pane: Locator, page: Page): Promise<unknown>
  press(pane: Locator, page: Page): Promise<unknown>
  /** What to look at, with room around it. */
  look(pane: Locator, page: Page): Locator
  room?: [top: number, right: number, bottom: number, left: number]
}
const button = (name: string) => (pane: Locator) => pane.getByRole('button', { name, exact: true }).click()
const box = (name: string) => (pane: Locator) => pane.locator(`[data-moving="${name}"]`)
const beat = (_: Locator, page: Page) => page.getByRole('button', { name: 'Step' }).click()
const FILMS: Record<string, Film> = {
  'menu-open': { press: button('Open menu'), look: (pane) => pane.getByRole('button', { name: 'Open menu' }), room: [10, 150, 270, 10] },
  'menu-close': { before: button('Open menu'), press: (_, page) => page.keyboard.press('Escape'), look: (pane) => pane.getByRole('button', { name: 'Open menu', includeHidden: true }), room: [10, 150, 270, 10] },
  popover: { press: beat, look: box('Popover'), room: [0, 8, 60, 8] },
  picker: { press: (pane) => pane.getByRole('option', { name: 'Fable 5.2' }).hover(), look: box('Picker'), room: [8, 8, 8, 8] },
  tabs: { press: (pane) => pane.getByRole('tab', { name: 'Terminal' }).click(), look: (pane) => pane.getByRole('tablist'), room: [8, 8, 8, 8] },
  'fold-close': { press: (pane) => box('Collapse')(pane).getByRole('button', { name: 'nexus' }).click(), look: box('Collapse'), room: [0, 8, 8, 8] },
  'fold-open': { before: (pane) => box('Collapse')(pane).getByRole('button', { name: 'nexus' }).click(), press: (pane) => box('Collapse')(pane).getByRole('button', { name: 'nexus' }).click(), look: box('Collapse'), room: [0, 8, 80, 8] },
  dialog: { press: button('Dialog'), look: (pane) => pane.page().getByRole('dialog'), room: [20, 20, 20, 20] },
  'dialog-close': { before: button('Dialog'), press: (_, page) => page.keyboard.press('Escape'), look: (pane) => pane.page().locator('[role="dialog"], [data-ghost].fixed.flex').first(), room: [20, 20, 20, 20] },
  // Notices wait while the window is behind another.
  toast: { before: async (pane, page) => (await button('Toast')(pane), await page.getByRole('region', { name: /Notifications/ }).getByRole('listitem').first().waitFor(), await page.evaluate("dispatchEvent(new Event('blur'))")), press: button('Toast'), look: (pane) => pane.page().getByRole('region', { name: /Notifications/ }).locator('ol'), room: [80, 10, 10, 10] },
  list: { press: beat, look: box('AnimatedList'), room: [0, 8, 40, 8] },
  'list-swap': { before: beat, press: beat, look: box('AnimatedList'), room: [0, 8, 40, 8] },
  swap: { press: beat, look: box('Swap'), room: [0, 8, 8, 8] },
}

const asked = process.argv.slice(2)
const films = Object.entries(FILMS).filter(([name]) => !asked.length || asked.some((one) => name.includes(one)))
const out = join(import.meta.dirname, '..', 'out', 'film')
await mkdir(out, { recursive: true })
const built = await buildPage()
const fake = await startFake({ page: built.folder })
const browser = await openBrowser()
const failed: string[] = []

/** Holds every motion that began, and shows it at `time`. */
const at = (page: Page, time: number) =>
  page.evaluate((time) => {
    for (const one of document.getAnimations()) {
      const { iterations, duration, delay = 0 } = one.effect!.getTiming()
      if (iterations === Infinity || one.timeline !== document.timeline) continue
      one.pause()
      // Never to its end: what is over is taken away.
      one.currentTime = Math.min(time, delay + Number(duration) - 0.01)
    }
    return document.getAnimations().filter((one) => one.timeline === document.timeline).length
  }, time)

async function strip(name: string, film: Film, scheme: 'light' | 'dark') {
  const page = await browser.newPage({ viewport: { width: 1500, height: 1700 }, deviceScaleFactor: 2 })
  page.setDefaultTimeout(60_000)
  try {
    await page.goto(`${fake.origin}/?world=default#/gallery`)
    const pane = page.locator(`[data-gallery-pane="${scheme}"]`)
    await pane.getByText('Type scale').waitFor()
    await page.waitForTimeout(600)
    if (film.before) {
      await film.before(pane, page)
      await page.waitForTimeout(700)
    }
    // What begins now goes at a hundredth of its speed, and so is still there to be held.
    const tools = await page.context().newCDPSession(page)
    await tools.send('Animation.enable')
    await tools.send('Animation.setPlaybackRate', { playbackRate: 0.01 })
    const [top, right, bottom, left] = film.room ?? [0, 0, 0, 0]
    const measure = async () => {
      const at = (await film.look(pane, page).boundingBox())!
      return { x: Math.max(0, at.x - left), y: Math.max(0, at.y - top), width: at.width + left + right, height: at.height + top + bottom }
    }
    const early = await film.look(pane, page).count() ? await measure() : undefined
    await film.press(pane, page)
    await page.waitForTimeout(150)
    if (!(await at(page, 0))) throw new Error('nothing moved')
    const clip = early ?? (await measure())
    const frames: string[] = []
    for (const time of TIMES) {
      await at(page, time)
      frames.push((await page.screenshot({ clip })).toString('base64'))
    }
    return { frames, clip }
  } catch (error) {
    failed.push(`${name} ${scheme}: ${String(error).split('\n').slice(0, 6).join(' ')}`)
  } finally {
    await page.close()
  }
}

const queue = [...films]
const worker = async () => {
  for (let film = queue.shift(); film; film = queue.shift()) {
    const [name, how] = film
    const strips = [await strip(name, how, 'light'), await strip(name, how, 'dark')]
    const sheet = await browser.newPage({ deviceScaleFactor: 1.5 })
    await sheet.setContent(
      `<body style="margin:0;display:inline-block;background:#888;font:12px sans-serif"><div style="display:flex;gap:4px;padding:4px">${TIMES.map((time, n) => `<div>${time} ms${strips.map((one) => one && `<img style="display:block;margin-top:4px" width="${one.clip.width}" src="data:image/png;base64,${one.frames[n]}">`).join('')}</div>`).join('')}</div></body>`,
    )
    await writeFile(join(out, `${name}.png`), await sheet.locator('body').screenshot())
    await sheet.close()
    console.log(name)
  }
}
await Promise.all([worker(), worker(), worker()])
await Promise.all([browser.close(), fake.close(), built.remove()])
if (failed.length) console.error(failed.join('\n'))
process.exit(failed.length ? 1 : 0)
