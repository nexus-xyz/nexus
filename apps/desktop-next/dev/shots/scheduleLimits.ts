import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const check = (hidden: boolean) => ({
  world: 'schedules',
  path: '/settings?section=schedules&row=sch_review',
  run: async (page: Page) => {
    await page.getByRole('main').getByRole('button', { name: 'Edit' }).click()
    const dialog = page.getByRole('dialog')
    const more = dialog.getByRole('button', { name: 'More options' })
    const limit = dialog.getByRole('textbox', { name: hidden ? /Stop after/ : /Maximum runs/ })
    await more.click()
    await limit.fill('2000')
    if (hidden) await more.click()
    await dialog.getByRole('button', { name: 'Save' }).click()
    await dialog.getByText(hidden ? /1440 minutes/ : /from 1 to 48/).waitFor()
    await dialog.locator('input[aria-invalid="true"]:focus').waitFor({ timeout: 2500 })
    if (!(await limit.evaluate((field) => {
      const rect = field.getBoundingClientRect()
      return field === document.activeElement && document.elementFromPoint(rect.x + 4, rect.y + 4) === field
        && !!document.getElementById(field.getAttribute('aria-describedby') ?? '')?.textContent
    }))) throw new Error('Show the limit that needs correction and associate its explanation')
  },
})

export default {
  daily: check(false),
  'daily-phone': { ...check(false), size: [390, 844] },
  timeout: check(true),
  'timeout-phone': { ...check(true), size: [390, 844] },
} satisfies Shots
