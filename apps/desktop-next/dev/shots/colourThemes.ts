import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const appearance = {
  path: '/settings?section=agents',
  run: async (page: Page) => {
    await page.evaluate(() => (location.hash = '#/settings?section=appearance'))
    await page.getByLabel('Theme file').setInputFiles({
      name: 'sea.json', mimeType: 'application/json',
      buffer: Buffer.from(JSON.stringify({ version: 1, name: 'Sea', light: { 'nx-bg': '#e8ffff', 'nx-fg': '#102030' } })),
    })
    await page.getByText('Sea', { exact: true }).waitFor()
    await page.getByRole('switch', { name: 'Agent logos' }).click()
  },
}
export default { wide: appearance, phone: { ...appearance, size: [390, 844] }, restore: { path: '/settings?section=appearance&row=default-interface', run: (page: Page) => page.getByRole('button', { name: 'Restore', exact: true }).waitFor() } } satisfies Shots
