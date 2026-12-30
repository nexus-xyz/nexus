import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const path = '/settings?section=bring-setup'
async function cancel(page: Page) {
  await page.getByRole('button', { name: 'Import 2' }).waitFor()
  page.once('dialog', (dialog) => dialog.dismiss())
  await page.getByRole('button', { name: 'Choose folder…' }).click()
  await page.getByRole('button', { name: 'Import 2' }).scrollIntoViewIfNeeded()
  if (await page.getByText('Saved', { exact: true }).count()) throw new Error('Cancelling the picker said Saved')
}

async function empty(page: Page) {
  await page.route('**/v1/skills', (route) => route.fulfill({ json: { skills: [] } }))
  await page.reload()
  await page.getByText('No skills yet').waitFor()
  await page.getByRole('region', { name: 'Your skills' }).getByRole('button', { name: 'Import settings' }).click()
  await page.getByRole('button', { name: 'Choose folder…' }).waitFor()
}

export default {
  cancel: { path, run: cancel },
  'cancel-phone': { path, size: [390, 844], run: cancel },
  empty: { path: '/settings?section=skills', run: empty },
} satisfies Shots
