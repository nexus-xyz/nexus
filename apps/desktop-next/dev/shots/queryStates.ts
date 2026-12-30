import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const path = '/settings?section=models'

async function coming(page: Page) {
  await page.route('**/v1/models?status=all', async (route) => {
    const response = await route.fetch()
    const { data } = await response.json()
    data.push({ ...data[0], name: 'Tomorrow', id: 'test/tomorrow', status: 'coming_soon' })
    await route.fulfill({ json: { data } })
  })
  await page.reload()
  const find = page.getByLabel('Search models')
  await find.fill('missing model')
  await page.getByText('No model matches.').waitFor()
  await find.fill('Tomorrow')
  await page.getByText('Tomorrow', { exact: true }).waitFor()
  if (await page.getByText('No model matches.').count()) throw new Error('A result and no match appear together')
}

const details = (failed = false) => ({
  path,
  refused: failed ? '503' : undefined,
  run: async (page: Page) => {
    let release!: () => void
    const held = new Promise<void>((resolve) => (release = resolve))
    for (const pattern of ['**/v1/budgets', '**/v1/analytics/usage?*']) {
      await page.route(pattern, (route) => failed ? route.fulfill({ status: 503, json: {} }) : held.then(() => route.continue()))
    }
    await page.getByRole('button', { name: 'Claude Opus 5.6', exact: true }).click()
    await page.getByText('Top people').waitFor()
    if (await page.getByText('Someone who left').count()) throw new Error('The name lookup did not say anyone left')
    await page.getByText(failed ? 'Name unavailable' : 'Loading name…').first().waitFor()
    if (failed) await page.getByText('Spend is unavailable.').waitFor()
    else {
      await page.getByRole('status', { name: 'Loading spend' }).waitFor()
      release()
      await page.getByRole('main').getByText('Ana Lima', { exact: true }).waitFor()
    }
  },
})

export default {
  coming: { path, run: coming },
  'coming-phone': { path, size: [390, 844], run: coming },
  pending: details(),
  'pending-phone': { ...details(), size: [390, 844] },
  failed: details(true),
  'failed-phone': { ...details(true), size: [390, 844] },
} satisfies Shots
