import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import { instead } from './often'
import type { Shots } from './shots'

const at = { world: 'workbench', path: '/session/cs_asks' }
const tray = (page: Page) => page.getByRole('region', { name: 'Commands for you to run' })

function sending(key: boolean) {
  return async (page: Page) => {
    await instead(page, 'changeTerminal')
    const list = tray(page)
    const row = list.getByRole('listitem').filter({ hasText: 'set -e' })
    const decline = row.getByRole('button', { name: 'Decline' })
    if (key) {
      await row.getByRole('button', { name: 'Review' }).click()
      const run = row.getByRole('button', { name: 'Run' })
      await run.waitFor()
      await page.waitForTimeout(700)
      await run.press('Enter')
      assert.ok(await run.isDisabled(), 'Run waits for the answer')
      assert.ok(await row.getByRole('button', { name: 'Edit' }).isDisabled())
    } else {
      await decline.click()
    }
    assert.ok(await decline.isDisabled(), 'Decline waits for the answer')
    assert.ok(await list.getByRole('button', { name: 'Decline all' }).isDisabled())
  }
}

function retry(key: boolean) {
  return async (page: Page) => {
    await instead(page, 'changeTerminal', 'Try the command again.')
    const row = tray(page).getByRole('listitem').filter({ hasText: 'set -e' })
    const decline = row.getByRole('button', { name: 'Decline' })
    if (key) await decline.press('Enter')
    else await decline.click()
    await page.getByText("Couldn't decline", { exact: true }).waitFor()
    assert.ok(await decline.isEnabled())
  }
}

export default {
  sending: { ...at, run: sending(false) },
  enter: { ...at, run: sending(true) },
  retry: { ...at, run: retry(false) },
  keyboard: { ...at, run: retry(true) },
} satisfies Shots
