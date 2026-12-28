import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const writes = {
  path: '/settings?section=appearance',
  run: async (page: Page) => {
    let enabled = true
    let puts = 0
    await page.route('**/v1/policies/agent-writes', async (route) => {
      if (route.request().method() === 'PUT') {
        enabled = route.request().postDataJSON().enabled
        puts++
      }
      return route.fulfill({ json: { enabled } })
    })
    await page.evaluate(() => (location.hash = '#/settings?section=connections'))
    await page.getByRole('switch', { name: 'Allow changes without asking in Nexus' }).click()
    await page.getByText('Confirm each change in Nexus.').waitFor()
    if (puts !== 1) throw new Error('Expected one change')
  },
}
export default { wide: writes, phone: { ...writes, size: [390, 844] } } satisfies Shots
