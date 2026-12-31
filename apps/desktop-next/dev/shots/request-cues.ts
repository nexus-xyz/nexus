import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const schedule = {
  world: 'schedules',
  run: async (page: Page) => {
    const row = page.getByRole('button', { name: /^Schedule (needs|approval)/ })
    const show = page.getByRole('button', { name: 'Show sidebar' })
    await show.or(row).first().waitFor()
    if (await show.isVisible()) await show.click()
    await row.waitFor()
    assert.ok(await row.evaluate((el) => {
      const text = document.createRange()
      text.selectNodeContents(el.firstChild!)
      return text.getBoundingClientRect().height <= parseFloat(getComputedStyle(el).lineHeight) && text.getBoundingClientRect().right <= el.getBoundingClientRect().right && getComputedStyle(el).textAlign === 'left'
    }), 'The request should fit one left-aligned line')
  },
}
export default {
  schedule,
  'schedule-phone': { ...schedule, size: [390, 844] },
  'schedule-tablet': { ...schedule, size: [760, 844] },
} satisfies Shots
