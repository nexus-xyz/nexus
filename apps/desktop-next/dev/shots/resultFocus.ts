import type { Locator, Page } from 'playwright-core'
import channels from './channels'
import files from './files'
import type { Shots } from './shots'

async function focus(page: Page, row: Locator) {
  await page.keyboard.press('Tab')
  await row.focus()
  const ring = await row.evaluate((el) => {
    const style = getComputedStyle(el)
    const width = parseFloat(style.outlineWidth)
    return el.matches(':focus-visible') && width > 0 && width + parseFloat(style.outlineOffset) <= 0
  })
  if (!ring) throw new Error('The focus outline extends outside the result')
}

const file = {
  ...files.search,
  run: async (page: Page) => {
    await files.search.run(page)
    await focus(page, page.getByRole('button').filter({ has: page.locator('mark') }).first())
  },
}

const message = {
  ...channels.search,
  run: async (page: Page) => {
    await channels.search.run(page)
    await focus(page, page.getByRole('dialog').getByRole('button', { name: /login redirect/ }).first())
  },
}

export default {
  file,
  'file-phone': { ...file, size: [390, 844] },
  message,
  'message-phone': { ...message, size: [390, 844] },
} satisfies Shots
