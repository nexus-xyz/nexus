import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const appearance = {
  path: '/settings?section=agents',
  run: async (page: Page) => {
    await page.route('**/v1/theme', (route) => route.fulfill({ json: { version: 0, selected: 'nexus', imported: [] } }))
    await page.evaluate(() => (location.hash = '#/settings?section=appearance'))
    await page.getByLabel('Theme file').setInputFiles({
      name: 'sea.json', mimeType: 'application/json',
      buffer: Buffer.from(JSON.stringify({ version: 1, name: 'Sea', light: { 'nx-bg': '#e8ffff', 'nx-fg': '#102030' } })),
    })
    await page.getByText('Sea', { exact: true }).waitFor()
    await page.getByRole('switch', { name: 'Agent logos' }).click()
  },
}
export default { wide: appearance, phone: { ...appearance, size: [390, 844] } } satisfies Shots
