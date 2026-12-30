import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// A design and a deck, edited by hand where they are, and what a speaker sees.

const world = 'canvases'
const design = '/library?tab=yours&open=page%3Apag_design'
const deck = '/library?tab=yours&open=page%3Apag_deck'
const inside = (page: Page) => page.frameLocator('iframe:not([aria-hidden=true])').first()
const there = (page: Page, words = 'Welcome to Acme') => inside(page).getByText(words).first().waitFor()
async function drag(page: Page, words: string, x: number, y: number) {
  const box = (await inside(page).getByText(words).first().boundingBox())!
  await page.mouse.move(box.x + 20, box.y + 10)
  await page.mouse.down()
  await page.mouse.move(box.x + 20 + x, box.y + 10 + y, { steps: 5 })
  await page.mouse.up()
}
async function retype(page: Page, words: string, next: string) {
  await inside(page).getByText(words).first().dblclick()
  await page.keyboard.type(next)
  await page.keyboard.press('Enter')
}
const saved = (page: Page) => page.getByRole('status').filter({ hasText: 'Saved as version' }).waitFor()
/** A second window of the same person on the same world. */
async function other(page: Page) {
  const second = await page.context().newPage()
  const tab = await page.evaluate(() => sessionStorage.getItem('nexus.tab')!)
  await second.addInitScript((name) => window.origin === 'null' || sessionStorage.setItem('nexus.tab', name), tab)
  await second.goto(page.url())
  await there(second)
  return second
}
async function moved(page: Page) {
  await there(page)
  await drag(page, 'Start', 30, 60)
  await saved(page)
}
async function speaker(page: Page) {
  await there(page, 'Where we are')
  const [win] = await Promise.all([page.waitForEvent('popup'), inside(page).getByRole('button', { name: 'Presenter view' }).click()])
  await win.getByText('Say hello').waitFor()
  await win.getByRole('button', { name: 'Next', exact: true }).click()
  await win.getByText('Name the two teams').waitFor()
  return win
}

export default {
  before: { world, path: design, run: there },
  'before-deck': { world, path: deck, run: (page) => there(page, 'Where we are') },
  open: { world, path: `${design}&edit=1`, run: async (page) => (await there(page), saved(page)) },
  'first-change': { world, path: design, run: moved },
  source: { world, path: design, run: async (page) => (await moved(page), page.getByRole('button', { name: 'Source' }).click(), page.getByRole('textbox', { name: 'Page source' }).waitFor()) },
  tweak: {
    world,
    path: `${design}&edit=1`,
    run: async (page) => {
      await there(page)
      await saved(page)
      await inside(page).getByRole('slider').focus()
      for (let i = 0; i < 24; i++) await page.keyboard.press('ArrowRight')
      await saved(page)
    },
  },
  two: {
    world,
    path: `${design}&edit=1`,
    run: async (page) => {
      await there(page)
      const second = await other(page)
      await page.getByLabel(/^Also editing/).waitFor()
      await retype(second, 'Welcome to Acme', 'Hello from Acme')
      await page.bringToFront()
      await there(page, 'Hello from Acme')
    },
  },
  deck: {
    world,
    path: deck,
    run: async (page) => {
      await there(page, 'Where we are')
      await retype(page, 'Where we are', 'Where we stand')
      await saved(page)
    },
  },
  'deck-order': {
    world,
    path: deck,
    run: async (page) => {
      await there(page, 'Where we are')
      await inside(page).getByRole('button', { name: 'Move later' }).click()
      await saved(page)
    },
  },
  'presenter-cover': {
    world,
    path: deck,
    run: async (page) => {
      await page.evaluate(() => void (window.open = () => null))
      await there(page, 'Where we are')
      await inside(page).getByRole('button', { name: 'Presenter view' }).click()
      await page.getByText('Say hello').waitFor()
      await page.waitForTimeout(500)
    },
  },
  // A colleague who may only read it sees what is typed before any version has it.
  reader: {
    world,
    path: '/library?tab=shared&open=art_d',
    run: async (page) => {
      await there(page)
      const tab = await page.evaluate(() => sessionStorage.getItem('nexus.tab')!)
      const second = await page.context().newPage()
      await second.addInitScript((name) => window.origin === 'null' || sessionStorage.setItem('nexus.tab', name), tab)
      await second.goto(page.url().replace(/#.*/, `#${design}`))
      await there(second)
      await retype(second, 'Welcome to Acme', 'Hello from Acme')
      await page.bringToFront()
      await there(page, 'Hello from Acme')
    },
  },
  phone: { world, size: [390, 844], path: design, run: moved },
  'presenter-phone': {
    world,
    size: [390, 844],
    path: deck,
    run: async (page) => {
      await page.evaluate(() => void (window.open = () => null))
      await there(page, 'Where we are')
      await inside(page).getByRole('button', { name: 'Presenter view' }).click()
      await page.getByText('Say hello').waitFor()
      await page.waitForTimeout(500)
    },
  },
  presenter: {
    world,
    path: deck,
    run: async (page) => {
      const win = await speaker(page)
      await win.setViewportSize({ width: 1280, height: 800 })
      await win.waitForTimeout(500)
      // The picture is of this window, so what the other one shows goes over it.
      const shot = `data:image/png;base64,${(await win.screenshot()).toString('base64')}`
      await page.evaluate((src) => document.body.append(Object.assign(new Image(), { src, style: 'position:fixed;inset:0;width:1280px;z-index:9999' })), shot)
    },
  },
} satisfies Shots
