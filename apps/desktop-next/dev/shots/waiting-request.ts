import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import crew from './crew'
import type { Shots } from './shots'

function dismiss(key: boolean) {
  return async (page: Page) => {
    const card = page.getByRole('group', { name: 'Start this in its own session?' })
    const button = card.getByRole('button', { name: 'Dismiss' })
    await button.waitFor()
    if (key) await button.press('Enter')
    else await button.click()
    await card.waitFor({ state: 'detached' })
    await page.waitForTimeout(350)
    assert.equal(await page.getByText(/can't show the request yet/).count(), 0)
  }
}

export default {
  click: { ...crew['held-dismissed'], run: dismiss(false) },
  enter: { ...crew['held-dismissed'], run: dismiss(true) },
  waiting: {
    ...crew.unlisted,
    run: async (page) => {
      await crew.unlisted.run(page)
      const note = page.getByRole('status').filter({ hasText: "can't show these requests" })
      assert.ok(await note.getByText('To cancel, press Stop.', { exact: true }).isVisible())
    },
  },
} satisfies Shots
