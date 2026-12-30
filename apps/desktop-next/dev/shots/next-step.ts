import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import composer from './composer'
import conversation from './conversation'
import plans from './plans'
import type { Shots } from './shots'

function hint(shot: Shots[string]) {
  return {
    ...shot,
    run: async (page: Page) => {
      await shot.run!(page)
      assert.ok(await page.getByText(/Continue in your browser/).isVisible())
    },
  }
}

export default {
  plans: hint(plans.signingInAgain),
  session: hint(plans.personOnlySigningIn),
  paused: {
    ...conversation.cut,
    run: async (page) => {
      await page.getByRole('button', { name: 'Resume', exact: true }).waitFor()
      assert.ok(await page.getByText(/Billed to your organization's key/).isVisible())
    },
  },
  queue: {
    ...composer['queue-own-first'],
    run: async (page) => {
      await composer['queue-own-first'].run(page)
      await page.mouse.move(0, 0)
      const row = page.getByRole('listitem').filter({ hasText: 'Then run the tests' })
      assert.ok(await row.getByText('Waits for the paused message above').isVisible())
    },
  },
} satisfies Shots
