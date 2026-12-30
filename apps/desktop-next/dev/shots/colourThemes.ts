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
export default { wide: appearance, phone: { ...appearance, size: [390, 844] }, themes, restore } satisfies Shots
