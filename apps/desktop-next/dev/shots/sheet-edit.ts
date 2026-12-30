import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// A sheet, edited by hand.

const path = '/library?tab=yours&open=page%3Apag_sheet&edit=1'
const cell = (page: Page, address: string) => page.locator(`[data-cell="${address}"]`)
const there = (page: Page) => cell(page, 'C8').getByText('$142,300').waitFor()
async function pull(page: Page, from: string, to: string) {
  await cell(page, from).hover()
  await page.mouse.down()
  await cell(page, to).hover()
  await page.mouse.up()
}
const menu = (page: Page, name: string) => page.getByRole('toolbar', { name: 'Sheet' }).getByRole('button', { name, exact: true }).click()
async function other(page: Page) {
  const second = await page.context().newPage()
  const tab = await page.evaluate(() => sessionStorage.getItem('nexus.tab')!)
  await second.addInitScript((name) => window.origin === 'null' || sessionStorage.setItem('nexus.tab', name), tab)
  await second.goto(page.url())
  await there(second)
  return second
}

export default {
  open: { path, run: there },
  several: { path, run: async (page) => (await there(page), pull(page, 'B2', 'D5')) },
  write: { path, run: async (page) => (await there(page), await cell(page, 'C8').dblclick(), page.getByLabel('Contents of C8').waitFor()) },
  choose: { path, run: async (page) => (await there(page), await cell(page, 'E4').click(), await page.getByRole('button', { name: 'Options of E4' }).click(), page.getByRole('menu').waitFor()) },
  fill: { path, run: async (page) => (await there(page), await pull(page, 'A2', 'C4'), menu(page, 'Fill color')) },
  format: { path, run: async (page) => (await there(page), await cell(page, 'C3').click(), menu(page, 'Number format')) },
  insert: { path, run: async (page) => (await there(page), await pull(page, 'A3', 'B4'), menu(page, 'Insert')) },
  edit: { path, run: async (page) => (await there(page), await pull(page, 'A3', 'B4'), menu(page, 'Edit')) },
  dropdown: { path, run: async (page) => (await there(page), await cell(page, 'E3').click(), await menu(page, 'Insert'), page.getByRole('menuitem', { name: 'Dropdown…' }).click()) },
  tab: { path, run: async (page) => (await there(page), page.getByRole('button', { name: 'Options of Plan' }).click()) },
  far: {
    path,
    run: async (page) => {
      await there(page)
      await page.getByRole('grid').evaluate((box) => box.scrollTo(400, 420))
      await cell(page, 'G30').waitFor()
    },
  },
  held: {
    path,
    run: async (page) => {
      await there(page)
      await cell(page, 'A1').click()
      await menu(page, 'Edit')
      await page.getByRole('menuitem', { name: 'Freeze column A' }).click()
      await page.getByRole('grid').evaluate((box) => box.scrollTo(260, 120))
    },
  },
  problem: {
    path,
    run: async (page) => {
      await there(page)
      await cell(page, 'B10').click()
      await page.keyboard.type('=C2/0')
      await page.keyboard.press('Enter')
      await cell(page, 'B10').getByText('#').waitFor()
    },
  },
  two: {
    path,
    run: async (page) => {
      await there(page)
      const second = await other(page)
      await page.getByLabel(/^Also editing/).waitFor()
      await pull(second, 'B4', 'C5')
      await page.bringToFront()
      await page.locator('[data-peer]').waitFor()
    },
  },
  phone: { size: [390, 844], path, run: async (page) => (await there(page), cell(page, 'B4').click()) },
  pane: {
    world: 'artifacts',
    path: '/session/cs_pages',
    size: [1440, 900],
    settings: { paneWidth: 700 },
    run: async (page) => {
      await page.getByRole('button', { name: 'Team costs Open' }).click()
      await page.getByRole('button', { name: 'Edit', exact: true }).click()
      await there(page)
    },
  },
} satisfies Shots
