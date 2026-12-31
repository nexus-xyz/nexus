import type { Page } from 'playwright-core'
import settings from './settings'
import type { Shots } from './shots'

const prices = {
  ...settings.providers,
  run: async (page: Page) => {
    await settings.providers.run(page)
    await page.getByRole('tab', { name: 'Provider keys', selected: true }).waitFor()
    const tab = page.getByRole('tab', { name: 'Provider prices' })
    if (!(await tab.count())) throw new Error('Name the tab for provider prices')
    await tab.click()
    await page.getByText(/Prices per million tokens/).first().waitFor()
    await page.getByText('Claude Opus 5.6').first().waitFor()
  },
}

export default { wide: prices, phone: { ...prices, size: [390, 844] } } satisfies Shots
