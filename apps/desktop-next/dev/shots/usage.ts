import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

/** A member knows how much is left, but not always which budget ran out. */
const blocked = (own: boolean) => ({
  world: 'used-up',
  path: '/settings?section=usage',
  run: async (page: Page) => {
    if (own) {
      await page.route('**/v1/budgets', (route) => route.fulfill({ json: { scope: 'own', people: [{ spentUsd: 100, limitUsd: 100, atLimit: true }] } }))
      await page.reload()
    }
    await page.getByText('You spent this month').waitFor()
    const notice = page.getByText(/^Used up\. New calls/)
    assert.match(await notice.innerText(), own ? /raises your limit/ : /raises the budget that ran out/)
  },
})

export default {
  blocked: blocked(false),
  'own-limit': blocked(true),
  // A server that reports shares but not how many pages were created.
  artifacts: {
    path: '/settings?section=usage-artifacts',
    run: async (page) => {
      await page.route('**/v1/analytics/artifacts?*', async (route) => {
        const response = await route.fetch()
        await route.fulfill({ response, json: { ...(await response.json()), pages: undefined } })
      })
      await page.reload()
      const last = page.locator('dt').filter({ hasText: 'Access requests' })
      await last.waitFor()
      const cells = await last.evaluate((label) => Array.from(label.closest('dl')!.children, (cell) => ({ width: cell.clientWidth, top: cell.getBoundingClientRect().top })))
      const widths = cells.map((cell) => cell.width)
      assert.equal(widths.length, 7)
      assert.ok(Math.max(...widths) - Math.min(...widths) <= 1, 'Keep figures aligned across rows')
      if (cells[0]!.top === cells[4]!.top) assert.equal(cells[5]!.top, cells[6]!.top, 'The last figure should not have a row to itself on a wide card')
    },
  },
} satisfies Shots
