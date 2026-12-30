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
const unavailable = (recover: boolean) => ({
  path: apps.path,
  refused: '503',
  run: async (page: Page) => {
    let down = true
    await page.route('**/v1/developer/clients', (route) => down
      ? route.fulfill({ status: 503, json: { error: { code: 'unavailable', message: 'The service is unavailable.' } } })
      : route.fulfill({ json: { clients: [], grantableScopes: [] } }))
    await page.evaluate(() => (location.hash = '#/settings?section=developer'))
    const retry = page.getByRole('button', { name: 'Try again' })
    await retry.waitFor()
    if (!recover) return
    down = false
    await retry.click()
    await page.getByLabel('App name').waitFor()
  },
})
export default { wide: apps, phone: { ...apps, size: [390, 844] }, unavailable: unavailable(false), recovered: unavailable(true) } satisfies Shots
