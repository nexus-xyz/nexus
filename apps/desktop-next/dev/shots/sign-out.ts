import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'
import plans from './plans'

const other = (keys: boolean) => ({
  path: '/settings?section=api-keys',
  run: async (page: Page) => {
    const app = page.getByRole('button', { name: /^Sign out .+/ })
    await app.waitFor()
    assert.equal(await app.innerText(), 'Sign out “laptop”')
    if (keys) await app.press('Enter')
    else await app.click()
    await page.getByRole('dialog', { name: 'Sign out “laptop”?' }).waitFor()
  },
})

export default {
  other: other(false),
  'other-keys': other(true),
  retry: {
    ...plans.signOutLeft,
    run: async (page) => {
      const sidebar = page.getByRole('button', { name: 'Show sidebar' })
      if (page.viewportSize()!.width < 720) await sidebar.click()
      await plans.signOutLeft.run(page)
      assert.ok(await page.getByText(/select “Stop this session too”/).isVisible())
    },
  },
} satisfies Shots
