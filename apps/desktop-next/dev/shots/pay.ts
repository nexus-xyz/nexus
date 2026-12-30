import type { Shots } from './shots'

export default {
  refused: { world: 'unpaid', path: '/session/ch_trip', run: (page) => page.getByText('Your Nexus credits are used up').waitFor() },
  narrow: { world: 'unpaid', path: '/session/ch_trip', size: [900, 640], run: (page) => page.getByRole('button', { name: 'Buy credits' }).waitFor() },
  spent: {
    world: 'spent',
    path: '/session/ch_trip',
    run: async (page) => {
      await page.getByText("Acme's budget is used up.").first().waitFor()
      await page.locator('main textarea:not([inert] *)').fill('And by plane?')
      if (await page.getByRole('button', { name: 'Send' }).isEnabled()) throw new Error('Send is on with no budget left')
    },
  },
  took: {
    world: 'conversation',
    path: '/session/cs_searched',
    run: async (page) => {
      await page.getByRole('button', { name: '2 sources' }).click()
      await page.getByRole('link', { name: 'Plan limits' }).waitFor()
      await page.getByText('· $0.18 · 41k tokens').waitFor()
    },
  },
} satisfies Shots
