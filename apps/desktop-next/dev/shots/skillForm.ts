import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const form = {
  path: '/settings?section=skills',
  run: async (page: Page) => {
    await page.getByRole('button', { name: 'release-notes', exact: true }).click()
    await page.getByRole('button', { name: /^More for/ }).click()
    await page.getByRole('menuitem', { name: 'Publish as setup…' }).click()
    await page.getByLabel('Address ending').fill('release-guide')
    await page.getByRole('switch', { name: 'List publicly' }).click()
  },
}
export default { wide: form, phone: { ...form, size: [390, 844] } } satisfies Shots
