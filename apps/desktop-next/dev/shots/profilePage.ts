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
/** An MCP server goes into the catalog, and then its next version. The form is shown filled in. */
const publish = {
  path: '/settings?section=profile',
  size: [1280, 1300] as [number, number],
  run: async (page: Page) => {
    const fill = async (summary: string) => {
      await page.getByRole('button', { name: 'Submit an MCP server' }).click()
      await page.getByLabel('Name', { exact: true }).fill('Weather MCP')
      await page.getByLabel('Description', { exact: true }).fill(summary)
      await page.getByLabel('Command', { exact: true }).fill('npx -y @acme/weather-mcp')
      await page.getByLabel('Environment variables').fill('ACME_API_KEY')
      await page.getByLabel('Repository').fill('https://github.com/acme/weather-mcp')
    }
    await fill('Forecasts for any city')
    await page.getByRole('button', { name: 'Publish', exact: true }).click()
    await page.getByText('It is in the catalog.').waitFor()
    await page.getByRole('button', { name: 'Done' }).click()
    await page.getByText('MCP server · Public · No installs yet').waitFor()
    await fill('Forecasts and warnings for any city')
    if (!(await page.getByRole('button', { name: 'Publish version 2' }).isEnabled())) throw new Error('No next version')
  },
}
/** The list on the page. */
const published = { ...publish, run: async (page: Page) => { await publish.run(page); await page.getByRole('button', { name: 'Publish version 2' }).click(); await page.getByRole('button', { name: 'Done' }).click(); await page.getByRole('button', { name: 'Share Weather MCP' }).click() } }
export default { wide: profile, phone: { ...profile, size: [390, 844] }, publish, 'publish-phone': { ...publish, size: [390, 844] }, published } satisfies Shots
