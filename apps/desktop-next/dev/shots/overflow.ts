import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const line = 'review-'.repeat(24) + 'complete'

async function readEnd(page: Page) {
  const block = page.locator('pre', { hasText: line })
  await block.scrollIntoViewIfNeeded()
  const canScroll = await block.evaluate((el) => el.scrollWidth > el.clientWidth && getComputedStyle(el).overflowX === 'auto')
  if (!canScroll) throw new Error('The end of the line is hidden')
  await block.focus()
  await page.keyboard.press('ArrowRight')
  await page.waitForFunction(() => document.querySelector('pre')!.scrollLeft > 0)
  await block.evaluate((el) => (el.scrollLeft = el.scrollWidth))
}

const setup = {
  path: '/project/pr_docs?tab=setup',
  run: async (page: Page) => {
    await page.route('**/v1/projects/pr_docs/setup', (route) => route.fulfill({ json: { status: 'ok', currentVersion: 1, script: 'echo ' + line } }))
    await page.reload()
    await readEnd(page)
  },
}
const audit = {
  path: '/settings?section=audit',
  run: async (page: Page) => {
    await page.route('**/v1/audit?*', async (route) => {
      const response = await route.fetch()
      const data = await response.json()
      data.events[0].metadata = { reason: line }
      await route.fulfill({ json: data })
    })
    await page.reload()
    await page.getByRole('button', { name: 'Member role changed', exact: true }).first().click()
    await page.getByRole('button', { name: 'Metadata', exact: true }).click()
    await readEnd(page)
  },
}
export default {
  setup,
  'setup-phone': { ...setup, size: [390, 844] },
  audit,
  'audit-phone': { ...audit, size: [390, 844] },
} satisfies Shots
