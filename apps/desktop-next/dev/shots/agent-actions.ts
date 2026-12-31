import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// What agents may do in the app, and a bot's request that waits in the Inbox. Each picture also checks what a press does.

const WORLD = 'agent-actions'
const box = (page: Page, group: string, name: string) => page.getByRole('region', { name: group }).getByRole('checkbox', { name, exact: true })
const request = (page: Page) => page.getByText('Triage bot wants to archive 7 sessions')

export default {
  settings: {
    world: WORLD,
    path: '/settings?section=agent-actions',
    size: [1000, 900],
    run: async (page) => {
      await box(page, 'Bots', 'Archive').waitFor()
      // The organization keeps Archive project from bots, though the person ticked it.
      assert.equal(await box(page, 'Bots', 'Archive project').isDisabled(), true)
      assert.equal(await box(page, 'Bots', 'Archive project').getAttribute('aria-checked'), 'false')
      assert.equal(await box(page, 'Cloud sessions', 'Archive project').isDisabled(), false)
      await box(page, 'Cloud sessions', 'Restore').click()
      await page.getByRole('region', { name: 'Cloud sessions' }).getByText('Saved').waitFor()
      assert.equal(await box(page, 'Cloud sessions', 'Restore').getAttribute('aria-checked'), 'true')
    },
  },
  waiting: {
    world: WORLD,
    path: '/inbox?view=needs',
    size: [900, 640],
    run: async (page) => {
      await request(page).waitFor()
      await page.getByText('Fix the login redirect wants to pin a project').waitFor()
      // An approval of another kind keeps its own card.
      await page.getByText('Nexus wants to merge a pull request').waitFor()
    },
  },
  approved: {
    world: WORLD,
    path: '/inbox?view=needs',
    size: [900, 640],
    run: async (page) => {
      await request(page).waitFor()
      const row = page.getByRole('listitem').filter({ has: request(page) })
      await row.getByRole('button', { name: 'Approve' }).click()
      await row.getByText('Sent to your computer').waitFor()
      const other = page.getByRole('listitem').filter({ hasText: 'wants to pin a project' })
      await other.getByRole('button', { name: 'Deny' }).click()
      await other.getByText('Denied').waitFor()
    },
  },
} satisfies Shots
