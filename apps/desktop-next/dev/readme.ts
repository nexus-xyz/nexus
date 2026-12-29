import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { Page } from 'playwright-core'
import { openBrowser } from './browser'
import { startFake } from './fake/server'
import { buildPage } from './page'

// `npm run readme` takes the pictures of the repository's README again, light and dark, on the made-up day of
// dev/fake/worlds/readme.ts. Each is a part of the real page on the brand's ground, the grey of the app's icon.

type Box = { x: number; y: number; width: number; height: number }
type Picture = {
  size: [number, number]
  path: string
  /** Does what is needed, and says which part of the window to show. */
  run(page: Page): Promise<Box>
  /** How many times its real size the part is. */
  zoom: number
}

const WINDOW = { width: 1280, height: 800 }
const TILE: [number, number] = [800, 667]
const assets = join(import.meta.dirname, '..', '..', '..', 'docs', 'assets', 'readme')

const changes = async (page: Page) => {
  await page.getByText('200 of 200').waitFor()
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Changes' }).click()
  await page.getByText('waitForResponse').first().waitFor()
}
const boxOf = async (page: Page, selector: string): Promise<Box> => (await page.locator(selector).first().boundingBox())!

const pictures: Record<string, Picture> = {
  hero: { size: [1660, 1100], path: '/session/cs_flaky', zoom: 1.17, run: async (page) => (await changes(page), { x: 0, y: 0, ...WINDOW }) },
  agents: {
    size: TILE,
    path: '/',
    zoom: 1.7,
    run: async (page) => {
      await page.locator('main').getByRole('button', { name: /Opus/ }).last().click()
      await page.getByRole('listbox', { name: 'Models' }).getByRole('option').first().waitFor()
      return boxOf(page, '[role=dialog]')
    },
  },
  workbench: {
    size: TILE,
    path: '/session/cs_flaky',
    zoom: 1.45,
    run: async (page) => {
      await changes(page)
      const pane = (await page.getByRole('tab', { name: 'Changes' }).boundingBox())!
      return { x: pane.x - 8, y: pane.y - 6, width: WINDOW.width - pane.x, height: 386 }
    },
  },
  sessions: { size: TILE, path: '/session/cs_flaky', zoom: 1.15, run: async (page) => (await page.getByText('200 of 200').waitFor(), { x: 0, y: 36, width: 300, height: 524 }) },
  anywhere: {
    size: TILE,
    path: '/',
    zoom: 1.9,
    run: async (page) => {
      await page.locator('main').getByRole('button', { name: /Worktree/ }).click()
      await page.getByText('Runs on its own machine', { exact: false }).waitFor()
      return boxOf(page, '[data-radix-popper-content-wrapper] > *')
    },
  },
}

const framed = (picture: string, theme: 'light' | 'dark', { size: [width, height], zoom }: Picture, box: Box) => {
  const dark = theme === 'dark'
  const [w, h] = [box.width * zoom, box.height * zoom]
  return `<!doctype html><style>
  body{margin:0;width:${width}px;height:${height}px;position:relative;overflow:hidden;background:transparent}
  div{position:absolute;inset:0;border-radius:24px;overflow:hidden;background:${dark ? 'linear-gradient(#26292d,#07080a)' : 'linear-gradient(#f4f4f5,#dededf)'}}
  img{position:absolute;width:${w}px;height:${h}px;left:${(width - w) / 2}px;top:${(height - h) / 2}px;border-radius:14px;box-shadow:${dark ? '0 40px 90px -30px #000a,0 0 0 1px #ffffff1a' : '0 30px 70px -30px #14161a59,0 0 0 1px #00000014'}}
  </style><div><img src="data:image/png;base64,${picture}"></div>`
}

const asked = process.argv.slice(2)
const built = await buildPage()
const fake = await startFake({ page: built.folder })
const browser = await openBrowser()
const failed: string[] = []

async function take([name, picture]: [string, Picture]) {
  const context = await browser.newContext({ viewport: WINDOW, deviceScaleFactor: 2, reducedMotion: 'reduce' })
  const page = await context.newPage()
  page.setDefaultTimeout(12_000)
  try {
    await page.goto(`${fake.origin}/?world=readme&chrome=mac#${picture.path}`, { timeout: 30_000 })
    await page.locator('html[data-ready]').waitFor({ timeout: 30_000 })
    const box = await picture.run(page)
    const paper = await browser.newPage({ viewport: { width: picture.size[0], height: picture.size[1] } })
    for (const theme of ['light', 'dark'] as const) {
      await page.emulateMedia({ colorScheme: theme, reducedMotion: 'reduce' })
      await page.waitForTimeout(500)
      if (name === 'hero') await page.evaluate(lights)
      await paper.setContent(framed((await page.screenshot({ clip: box })).toString('base64'), theme, picture, box))
      await writeFile(join(assets, `${name}-${theme}.png`), await paper.screenshot({ omitBackground: true }))
    }
    console.log(name)
  } catch (error) {
    await page.screenshot({ path: join(import.meta.dirname, '..', 'out', `readme-${name}.failed.png`) })
    failed.push(`${name}: ${String(error).split('\n').slice(0, 4).join(' ')}`)
  }
  await context.close()
}

/** A Mac draws these three itself, so the page only leaves room for them. */
const lights = `document.querySelector('#lights') || document.body.insertAdjacentHTML('beforeend', '<div id="lights">' + ['#ff5f57','#febc2e','#28c840'].map((colour, i) => '<i style="position:fixed;z-index:99;top:12px;left:' + (19 + i * 20) + 'px;width:12px;height:12px;border-radius:50%;background:' + colour + '"></i>').join('') + '</div>')`

await Promise.all(Object.entries(pictures).filter(([name]) => !asked.length || asked.includes(name)).map(take))
await Promise.all([browser.close(), fake.close(), built.remove()])
if (failed.length) console.error(failed.join('\n'))
process.exit(failed.length ? 1 : 0)
