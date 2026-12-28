import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const installed = {
  path: '/settings?section=appearance',
  run: async (page: Page) => {
    const items = [
      { handle: 'sam', slug: 'reports', title: 'Reports', version: 1, latestVersion: 2, updateAvailable: true },
      { handle: 'ana', slug: 'draft', version: 1 },
    ]
    await page.route('**/v1/profile/installs', (route) => route.fulfill({ json: { items } }))
    await page.evaluate(() => (location.hash = '#/settings?section=installed'))
    await page.getByText(/Unpublished/).waitFor()
    await page.getByRole('button', { name: 'Update', exact: true }).waitFor()
  },
}
export default { wide: installed, phone: { ...installed, size: [390, 844] } } satisfies Shots
