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
      await page.getByRole('button', { name: 'Cloud', exact: true }).first().click()
      await page.getByText('Local', { exact: true }).last().click()
      await page.getByText('Worktree', { exact: true }).first().waitFor()
    },
  },
  choose: {
    world: 'two-folders',
    run: async (page) => {
      await page.locator('span[role="img"][title]').first().waitFor()
      await page.getByText('docs', { exact: true }).first().hover()
      await page.getByRole('button', { name: 'New session in docs' }).click()
      await page.getByRole('button', { name: 'Cloud', exact: true }).first().click()
      await page.getByText('Local', { exact: true }).last().click()
      await page.getByText('Which folder should docs use on this computer?').waitFor()
    },
  },
} satisfies Shots
