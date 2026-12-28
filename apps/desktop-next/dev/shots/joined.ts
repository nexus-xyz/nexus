import type { Shots } from './shots'

export default {
  sessions: {
    world: 'joined',
    run: async (page) => {
      await page.locator('span[role="img"][title]').first().waitFor()
      await page.getByText('Rewrite the quick start', { exact: true }).first().waitFor()
    },
  },
  start: {
    world: 'joined',
    run: async (page) => {
      await page.locator('span[role="img"][title]').first().waitFor()
      await page.getByText('docs', { exact: true }).first().hover()
      await page.getByRole('button', { name: 'New session in docs' }).click()
      await page.getByRole('menuitem', { name: /On this computer/ }).waitFor()
    },
  },
} satisfies Shots
