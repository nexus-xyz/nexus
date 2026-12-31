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
    await press(page.getByRole('button', { name: 'Publish current theme', exact: true }))
    const dialog = page.getByRole('dialog', { name: 'Publish Sea?' })
    await dialog.getByText('Anyone can find and use these colors').waitFor()
    if (saved) throw new Error('Wait for confirmation')
    await press(dialog.getByRole('button', { name: 'Publish' }))
    await page.getByText('Sea is published').waitFor()
    if (!saved) throw new Error('No theme saved')
  },
})
/**
 * Pixel art made here (no art is kept in the repository), 192 by 108, drawn 4 times bigger: a sky, clouds, far hills,
 * trees on the horizon, grass and a path.
 */
function upscaledArt() {
  const [w, h, land] = [192, 108, 56]
  const at = (x: number, y: number): [number, number, number] => {
    if (y < land) {
      if (y >= land - 8 - Math.round(5 * Math.sin(x / 11) + 2 * Math.sin(x / 4))) return [96, 104, 150]
      const cloud = (top: number, from: number, long: number) => y >= top && y < top + 4 && (x + 300 - from) % 96 < long - (y - top) * 4
      if (cloud(10, 12, 40) || cloud(22, 60, 28)) return [244, 236, 240]
      return [40 + y * 3, 30 + y * 2, 90 + y]
    }
    if (Math.abs(x - w / 2 - (y - land) * 0.6) < 2 + (y - land) / 8) return [176, 146, 104]
    if (y < land + 6 && x % 23 < 6) return [36, 76, 54]
    return (x + y) % 6 === 0 ? [60, 128, 60] : [74, 150, 70]
  }
  return png(w * 4, h * 4, (x, y) => at(x >> 2, y >> 2))
}
/** The person's theme, worn, with a picture as its background: everything after the pick is the app's. */
async function wearPicture(page: Page) {
  await importSea(page)
  await page.getByRole('button', { name: 'Apply', exact: true }).click()
  await page.getByLabel('Background picture').setInputFiles({ name: 'field.png', mimeType: 'image/png', buffer: upscaledArt() })
  await page.getByText('Drawn behind New session, and published with the theme.').waitFor()
}
/** Publishing takes the theme as it is worn: the preview, then both pictures and the background go with the publish. */
const background = (publish: boolean) => ({
  path: appearance.path,
  run: async (page: Page) => {
    await wearPicture(page)
    let manifest: { background?: { scene: string; size: number[]; clouds: number; wind: number } } = {}
    await page.route('**/v1/profile/items', (route) => {
      manifest = route.request().postDataJSON().manifest
      return route.fulfill({ json: { slug: route.request().postDataJSON().slug, handle: 'sam' } })
    })
    await page.getByRole('button', { name: 'Publish current theme', exact: true }).click()
    const dialog = page.getByRole('dialog')
    await dialog.locator('[data-pixel-scene][data-ready]').waitFor()
    if (!publish) return
    await dialog.getByRole('button', { name: 'Publish', exact: true }).click()
    await page.getByText('Sea is published').waitFor()
    const scene = manifest.background
    if (!scene?.scene.startsWith('sha256:') || scene.size.join() !== '192,108' || scene.clouds !== 0.55 || scene.wind !== 0.5) throw new Error('No background published')
  },
})
/** "Publish current theme" from the palette, anywhere: one confirm for what is on screen, nothing to choose. */
const fromPalette = {
  path: appearance.path,
  run: async (page: Page) => {
    await wearPicture(page)
    await page.evaluate(() => (location.hash = '#/'))
    await page.locator('canvas[data-pixel-scene][data-ready]').waitFor()
    await page.keyboard.press('Control+k')
    await page.getByRole('combobox', { name: 'Search or jump to' }).fill('publish current')
    await page.getByRole('option', { name: /^Publish current theme/ }).click()
    await page.getByRole('dialog', { name: 'Publish Sea?' }).locator('[data-pixel-scene][data-ready]').waitFor()
  },
}
/** The worn background behind New session, at a window of `size`: it fills it, with no empty or stretched part. */
const behind = (size: [number, number]) => ({
  path: appearance.path,
  size,
  run: async (page: Page) => {
    await wearPicture(page)
    await page.evaluate(() => (location.hash = '#/'))
    await page.locator('canvas[data-pixel-scene][data-ready]').waitFor()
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
  'publish-from-palette': fromPalette,
  'behind-800x600': behind([800, 600]),
  'behind-1280x720': behind([1280, 720]),
  'behind-1920x1080': behind([1920, 1080]),
  'behind-ultrawide': behind([2560, 1080]),
  'behind-3440x1440': behind([3440, 1440]),
  'behind-tall': behind([1024, 1366]),
  'behind-small': behind([480, 360]),
  without,
  wide: appearance,
  phone: { ...appearance, size: [390, 844] },
  themes,
  restore,
} satisfies Shots
