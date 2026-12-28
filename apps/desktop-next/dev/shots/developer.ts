import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const apps = {
  path: '/settings?section=appearance',
  run: async (page: Page) => {
    const clients: object[] = []
    await page.route('**/v1/developer/clients', async (route) => {
      if (route.request().method() === 'POST') {
        clients.push({ ...route.request().postDataJSON(), id: 'nxc_example' })
        return route.fulfill({ json: clients[0] })
      }
      return route.fulfill({ json: { clients, grantableScopes: ['models.use', 'chat.ask'] } })
    })
    await page.evaluate(() => (location.hash = '#/settings?section=developer'))
    await page.getByLabel('App name').fill('Example app')
    await page.getByLabel('models.use').check()
    await page.getByRole('button', { name: 'Register' }).click()
    await page.getByText('nxc_example').waitFor()
    if (clients.length !== 1) throw new Error('Registered more than once')
  },
}
export default { wide: apps, phone: { ...apps, size: [390, 844] } } satisfies Shots
