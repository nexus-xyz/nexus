import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const profile = {
  path: '/settings?section=appearance',
  run: async (page: Page) => {
    const data = { public: false, shown: false, title: 'Designer', links: [] }
    await page.route('**/v1/profile', async (route) => {
      if (route.request().method() === 'PATCH') Object.assign(data, route.request().postDataJSON())
      return route.fulfill({ json: data })
    })
    await page.evaluate(() => (location.hash = '#/settings?section=profile'))
    await page.getByLabel('Link 1', { exact: true }).fill('https://example.com')
    await page.getByRole('button', { name: 'Save', exact: true }).click()
    await page.getByText('Saved', { exact: true }).waitFor()
    if (data.links.length !== 1) throw new Error('Link missing')
  },
}
export default { wide: profile, phone: { ...profile, size: [390, 844] } } satisfies Shots
