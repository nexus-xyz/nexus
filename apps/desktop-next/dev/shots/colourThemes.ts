import type { Locator, Page } from 'playwright-core'
import type { Shots } from './shots'

async function importSea(page: Page) {
  await page.evaluate(() => (location.hash = '#/settings?section=appearance'))
  await page.getByLabel('Theme file').setInputFiles({
    name: 'sea.json', mimeType: 'application/json',
    buffer: Buffer.from(JSON.stringify({ version: 1, name: 'Sea', light: { 'nx-bg': '#e8ffff', 'nx-fg': '#102030' } })),
  })
  await page.getByText('Sea', { exact: true }).waitFor()
}
const appearance = {
  path: '/settings?section=agents',
  run: async (page: Page) => {
    await importSea(page)
    await page.getByRole('switch', { name: 'Agent logos' }).click()
  },
}
/** A theme that comes with Nexus is worn at once, and one of VS Code is read with its comments. */
const themes = {
  path: '/settings?section=appearance',
  run: async (page: Page) => {
    const main = () => page.evaluate(() => document.documentElement.style.getPropertyValue('--color-background'))
    await page.getByRole('combobox', { name: 'Colors' }).click()
    await page.getByRole('option', { name: 'Harbor' }).click()
    await page.waitForFunction(() => document.documentElement.style.getPropertyValue('--color-background').includes('#121b25'))
    await page.getByLabel('Theme file').setInputFiles({
      name: 'night.json', mimeType: 'application/json',
      buffer: Buffer.from('// Night\n{ "name": "Night", "type": "dark", "colors": { "editor.background": "#1b1030", "editor.foreground": "#f0e8ff", "sideBar.background": "#160c28", } }'),
    })
    await page.getByRole('button', { name: 'Apply' }).click()
    await page.waitForFunction(() => document.documentElement.style.getPropertyValue('--color-background').includes('#1b1030'))
    if (!(await main())) throw new Error('No color')
  },
}
const restore = { path: '/settings?section=appearance&row=default-interface', run: (page: Page) => page.getByRole('button', { name: 'Restore', exact: true }).waitFor() }
const publish = (keyboard: boolean) => ({
  path: appearance.path,
  run: async (page: Page) => {
    await importSea(page)
    await page.getByRole('button', { name: 'Apply', exact: true }).click()
    let saved = false
    await page.route('**/v1/profile/items', (route) => {
      const { slug, kind, visibility } = route.request().postDataJSON()
      if (kind !== 'theme' || visibility !== 'public') throw new Error('Expected a public theme')
      saved = true
      return route.fulfill({ json: { slug, handle: 'sam' } })
    })
    const press = (target: Locator) => keyboard ? target.press('Enter') : target.click()
    await press(page.getByRole('button', { name: 'Publish', exact: true }))
    const dialog = page.getByRole('dialog')
    await dialog.getByText('Anyone can find and use these colors.').waitFor()
    if (saved) throw new Error('Wait for confirmation')
    await press(dialog.getByRole('button', { name: 'Publish' }))
    await page.getByText('Theme published').waitFor()
    if (!saved) throw new Error('No theme saved')
  },
})
const failed = (retry: boolean) => ({
  path: appearance.path,
  refused: '503',
  run: async (page: Page) => {
    await page.route('**/v1/theme', (route) => route.fulfill({ status: 503, json: { error: { message: 'Try later.' } } }))
    await page.evaluate(() => (location.hash = '#/settings?section=appearance'))
    const card = page.getByRole('region', { name: 'Color themes' })
    await card.scrollIntoViewIfNeeded()
    const again = card.getByRole('button', { name: 'Try again' })
    await again.waitFor()
    if (!retry) return
    await page.unroute('**/v1/theme')
    await again.click()
    await card.getByRole('combobox', { name: 'Colors' }).waitFor()
  },
})
const without = {
  world: 'no-account',
  search: '&none',
  alone: true as const,
  path: '/settings?section=appearance',
  run: async (page: Page) => {
    await page.getByRole('region', { name: 'Color themes' }).getByRole('button', { name: /Sign in/ }).click()
    await page.getByRole('region', { name: /without an account/ }).waitFor()
  },
}
export default {
  failed: failed(false),
  recovered: failed(true),
  published: publish(false),
  'published-keyboard': publish(true),
  without,
  wide: appearance,
  phone: { ...appearance, size: [390, 844] },
  themes,
  restore,
} satisfies Shots
