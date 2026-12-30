import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// A whiteboard, edited by hand.

const path = '/library?tab=yours&open=page%3Apag_board&edit=1'
const there = (page: Page) => page.locator('[data-shape="d"]').waitFor()
const middle = async (page: Page, id: string) => ((box) => ({ x: box.x + box.width / 2, y: box.y + box.height / 2 }))((await page.locator(`[data-shape="${id}"]`).boundingBox())!)
async function press(page: Page, id: string) {
  const { x, y } = await middle(page, id)
  await page.mouse.click(x, y)
}
async function around(page: Page, from: string, to: string) {
  const [a, b] = [(await page.locator(`[data-shape="${from}"]`).boundingBox())!, (await page.locator(`[data-shape="${to}"]`).boundingBox())!]
  await page.mouse.move(a.x - 12, a.y - 12)
  await page.mouse.down()
  await page.mouse.move(b.x + b.width + 12, b.y + b.height + 12, { steps: 4 })
}
async function other(page: Page) {
  const second = await page.context().newPage()
  const tab = await page.evaluate(() => sessionStorage.getItem('nexus.tab')!)
  await second.addInitScript((name) => window.origin === 'null' || sessionStorage.setItem('nexus.tab', name), tab)
  await second.goto(page.url())
  await there(second)
  return second
}
const open = (page: Page, name: string) => page.getByRole('toolbar', { name: 'Selection' }).getByRole('button', { name, exact: true }).click()

export default {
  open: { path, run: there },
  one: { path, run: async (page) => (await there(page), press(page, 'b')) },
  color: { path, run: async (page) => (await there(page), await press(page, 'b'), open(page, 'Color')) },
  arrow: { path, run: async (page) => (await there(page), await press(page, 'ab'), open(page, 'Arrow')) },
  several: { path, run: async (page) => (await there(page), await around(page, 'e', 'f'), page.mouse.up()) },
  box: { path, run: async (page) => (await there(page), around(page, 'e', 'f')) },
  ask: { path, run: async (page) => (await there(page), await around(page, 'e', 'f'), await page.mouse.up(), open(page, 'Ask Nexus')) },
  asked: { path, run: async (page) => (await there(page), await around(page, 'e', 'f'), await page.mouse.up(), await open(page, 'Ask Nexus'), await page.getByRole('menuitem', { name: 'Group by theme' }).click(), page.getByText('Change only these shapes').waitFor()) },
  more: { path, run: async (page) => (await there(page), await press(page, 'd'), open(page, 'More')) },
  write: {
    path,
    run: async (page) => {
      await there(page)
      const { x, y } = await middle(page, 'c')
      await page.mouse.dblclick(x, y)
      await page.getByRole('textbox', { name: 'Text' }).pressSequentially('Has a project, or a folder?')
    },
  },
  made: {
    path,
    run: async (page) => {
      await there(page)
      await page.keyboard.press('f')
      await around(page, 'e', 'f')
      await page.mouse.up()
      await page.keyboard.press('Escape')
      await page.keyboard.press('p')
      const { x, y } = await middle(page, 'd')
      await page.mouse.move(x - 180, y + 80)
      await page.mouse.down()
      for (let n = 0; n <= 20; n++) await page.mouse.move(x - 180 + n * 16, y + 80 + Math.sin(n / 1.5) * 18)
      await page.mouse.up()
      await page.keyboard.press('Escape')
      await page.keyboard.press('Shift+1')
    },
  },
  two: {
    path,
    run: async (page) => {
      await there(page)
      const second = await other(page)
      await page.getByLabel(/^Also editing/).waitFor()
      const { x, y } = await middle(second, 'b')
      await second.mouse.click(x, y)
      await second.mouse.move(x + 40, y + 60)
      await page.bringToFront()
      await page.locator('[data-peer]').waitFor()
    },
  },
  phone: { size: [390, 844], path, run: async (page) => (await there(page), press(page, 'e')) },
  pane: {
    world: 'artifacts',
    path: '/session/cs_pages',
    size: [1440, 900],
    settings: { paneWidth: 700 },
    run: async (page) => {
      await page.getByRole('button', { name: 'Onboarding flow Open' }).click()
      await page.getByRole('button', { name: 'Edit', exact: true }).click()
      await there(page)
      await press(page, 'a')
    },
  },
} satisfies Shots
