import assert from 'node:assert/strict'
import type { Locator, Page } from 'playwright-core'
import artifacts from './artifacts'
import type { Shots } from './shots'

async function date(page: Page, row: Locator) {
  const time = row.locator('time')
  await time.scrollIntoViewIfNeeded()
  const box = await time.boundingBox()
  assert.ok(box)
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2)
  await page.locator('iframe:not([aria-hidden=true])').first().waitFor()
}

const list = {
  path: '/library',
  settings: { gallery: false },
  run: async (page: Page) => {
    const row = page.getByRole('listitem').filter({ hasText: 'Spend dashboard' }).first()
    await row.getByRole('button', { name: 'Actions for Spend dashboard' }).click()
    await page.getByRole('menu').waitFor()
    await page.keyboard.press('Escape')
    await date(page, row)
  },
}
const pane = {
  ...artifacts.list,
  run: async (page: Page) => {
    await artifacts.list.run(page)
    const tools = page.getByRole('complementary', { name: 'Session tools' })
    await date(page, tools.getByRole('listitem').filter({ hasText: 'Spend dashboard' }))
  },
}

const size: [number, number] = [390, 844]
export default {
  list,
  'list-phone': { ...list, size },
  pane,
  'pane-phone': { ...pane, size },
} satisfies Shots
