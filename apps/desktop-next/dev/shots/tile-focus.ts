import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const theme = {
  path: '/settings?section=appearance',
  run: async (page: Page) => {
    const picked = page.getByRole('radiogroup', { name: 'Theme', exact: true }).getByRole('radio', { checked: true })
    await picked.focus()
    await page.keyboard.press('Tab')
    await page.keyboard.press('Shift+Tab')
    assert.ok(await picked.evaluate((el) => {
      const style = getComputedStyle(el.firstElementChild!)
      return el.matches(':focus-visible') && style.boxShadow !== 'none' && style.outlineStyle === 'solid' && parseFloat(style.outlineOffset) > 0
    }), 'Focus needs its own outline outside the selection ring')
  },
}
export default { theme, 'theme-phone': { ...theme, size: [390, 844] } } satisfies Shots
