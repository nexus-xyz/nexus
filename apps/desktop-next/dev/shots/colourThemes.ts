import type { Locator, Page } from 'playwright-core'
import { png } from '../fake/pixelScene'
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
    await press(page.getByRole('button', { name: 'Publish…', exact: true }))
    const dialog = page.getByRole('dialog')
    await dialog.getByText('Anyone can find and use these colors').waitFor()
    if (saved) throw new Error('Wait for confirmation')
    await press(dialog.getByRole('button', { name: 'Publish' }))
    await page.getByText('Theme published').waitFor()
    if (!saved) throw new Error('No theme saved')
  },
})
/** Pixel art made here (no art is kept in the repository), 128 by 72, drawn 4 times bigger: sky, a cloud, hills, grass. */
function upscaledArt() {
  const at = (x: number, y: number): [number, number, number] => {
    if (y < 34) {
      if (y >= 30 - Math.round(3 * Math.sin(x / 7))) return [96, 104, 150]
      if (y >= 8 && y < 12 && x % 64 >= 10 && x % 64 < 40 - (y - 8) * 3) return [244, 236, 240]
      return [40 + y * 4, 30 + y * 2, 90 + y]
    }
    if (Math.abs(x - 64 - (y - 34) * 0.6) < 2 + (y - 34) / 8) return [176, 146, 104]
    if (y < 40 && x % 21 < 5) return [36, 76, 54]
    return (x + y) % 6 === 0 ? [60, 128, 60] : [74, 150, 70]
  }
  return png(512, 288, (x, y) => at(x >> 2, y >> 2))
}
/** A background for the theme: its grid found, its mask made, the scene drawn; then both pictures go with the publish. */
const background = (publish: boolean) => ({
  path: appearance.path,
  run: async (page: Page) => {
    await importSea(page)
    await page.getByRole('button', { name: 'Apply', exact: true }).click()
    let manifest: { background?: { scene: string; size: number[] } } = {}
    await page.route('**/v1/profile/items', (route) => {
      manifest = route.request().postDataJSON().manifest
      return route.fulfill({ json: { slug: route.request().postDataJSON().slug, handle: 'sam' } })
    })
    await page.getByRole('button', { name: 'Publish…', exact: true }).click()
    const dialog = page.getByRole('dialog')
    await dialog.getByLabel('Background picture').setInputFiles({ name: 'field.png', mimeType: 'image/png', buffer: upscaledArt() })
    await dialog.getByText('128×72 pixels, rebuilt from its 4-pixel grid').waitFor()
    await dialog.locator('[data-pixel-scene][data-ready]').waitFor()
    if (!publish) return
    await dialog.getByRole('button', { name: 'Publish', exact: true }).click()
    await page.getByText('Theme published').waitFor()
    if (!manifest.background?.scene.startsWith('sha256:') || manifest.background.size.join() !== '128,72') throw new Error('No background published')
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
  background: background(false),
  'background-published': background(true),
  without,
  wide: appearance,
  phone: { ...appearance, size: [390, 844] },
  themes,
  restore,
} satisfies Shots
