import type { Page } from 'playwright-core'
import type { Shots } from './shots'

async function local(page: Page) {
  await page.getByText('Rewrite the quick start', { exact: true }).first().waitFor()
  await page.getByText('docs', { exact: true }).first().hover()
  await page.getByRole('button', { name: 'New session in docs' }).click()
  await page.getByRole('button', { name: 'Cloud', exact: true }).first().click()
  await page.getByText('Local', { exact: true }).last().click()
}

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
      await local(page)
      await page.getByRole('button', { name: 'Use a new worktree' }).waitFor()
    },
  },
  missing: {
    world: 'download',
    run: async (page) => {
      await local(page)
      await page.getByText(/its 2 repositories in your home folder/).waitFor()
    },
  },
  download: {
    world: 'download',
    run: async (page) => {
      await local(page)
      await page.getByRole('button', { name: 'Download', exact: true }).click()
      await page.getByText(/Receiving objects/).first().waitFor()
    },
  },
  failed: {
    world: 'download-failed',
    run: async (page) => {
      await local(page)
      await page.locator('main textarea').first().fill('Update the getting started guide')
      await page.getByRole('button', { name: 'Download', exact: true }).click()
      await page.getByRole('button', { name: 'Run in the cloud' }).waitFor()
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
