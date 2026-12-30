import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import start from './start'
import type { Shots } from './shots'

const stop = {
  ...start['starting-cloud'],
  run: async (page: Page) => {
    await start['starting-cloud'].run(page)
    const button = page.locator('[data-begins]').getByRole('button', { name: 'Stop', exact: true })
    assert.ok(await button.evaluate((el) => [el, el.parentElement!].some((one) => parseFloat(getComputedStyle(one).transitionDelay) > 0)), 'Stop has no delay')
  },
}

const jump = {
  path: '/session/cs_login',
  settings: { reduceMotion: true },
  size: [1280, 480] as [number, number],
  run: async (page: Page) => {
    await page.getByText('All 48 tests pass.').waitFor()
    const log = page.getByRole('log')
    await log.hover()
    await page.mouse.wheel(0, -600)
    const end = page.getByRole('button', { name: 'Go to the end' })
    await end.waitFor()
    await log.evaluate((el) => {
      const scroll = el.scrollTo.bind(el)
      el.scrollTo = (options?: ScrollToOptions | number, y?: number) => {
        if (typeof options === 'number') return scroll(options, y ?? 0)
        if (options?.behavior === 'smooth') el.dataset.smooth = 'yes'
        scroll(options)
      }
    })
    await end.click()
    await end.waitFor({ state: 'detached' })
    assert.equal(await log.getAttribute('data-smooth'), null)
  },
}
export default {
  stop,
  'stop-phone': { ...stop, size: [390, 844] },
  jump,
  'jump-phone': { ...jump, size: [390, 480] },
} satisfies Shots
