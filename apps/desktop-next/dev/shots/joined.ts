import type { Shots } from './shots'

export default {
  sessions: {
    world: 'joined',
    run: async (page) => {
      await page.locator('span[role="img"][title]').first().waitFor()
      await page.getByText('Rewrite the quick start', { exact: true }).first().waitFor()
    },
  },
} satisfies Shots
