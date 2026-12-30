import type { Page } from 'playwright-core'
import type { Shots } from './shots'

async function lastFile(page: Page) {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Changes' }).click()
  await page.getByRole('button', { name: 'File list', exact: true }).click()
  const filter = page.getByLabel('Filter by path')
  await filter.fill('login')
  await page.getByRole('button', { name: 'Discard the changes in src/auth/login.ts' }).click()
  // Hold through the dialog's guard against accidental clicks.
  await page.getByRole('dialog').getByRole('button', { name: 'Discard' }).click({ delay: 500 })
  await page.getByText('No file matches').waitFor()
  await filter.waitFor()
}

export default {
  active: { path: '/session/cs_login', run: lastFile },
  cleared: {
    path: '/session/cs_login',
    run: async (page) => {
      await lastFile(page)
      await page.getByLabel('Filter by path').press('Escape')
      await page.getByRole('group', { name: /Changes by line/ }).getByText('safeNext').first().waitFor()
    },
  },
} satisfies Shots
