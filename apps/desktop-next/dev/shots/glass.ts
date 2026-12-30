import type { Shots } from './shots'

// The see-through window over a painted desktop (`&wallpaper`), as the GPUI app's NEXUS_FROST_PREVIEW has it.

const session: Shots[string] = {
  path: '/session/cs_login',
  search: '&wallpaper',
  run: async (page) => {
    await page.getByText('All 48 tests pass.').waitFor()
  },
}

const over = (seeThrough: number): Shots[string] => ({
  world: 'long',
  path: '/session/cs_long',
  settings: { seeThrough },
  search: '&wallpaper',
  run: async (page) => {
    await page.getByText(/Module 150 uses/).waitFor()
    await page.getByRole('log').hover()
    await page.mouse.wheel(0, -2600)
    await page.getByRole('button', { name: 'Go to the end' }).hover()
    await page.getByRole('tooltip').waitFor()
  },
})

/** Coloured Meadow on the window at a Transparency: 0 Opaque, 40 Frost, 70 Glass. */
const meadow = (seeThrough: number): Shots[string] => ({
  settings: { seeThrough },
  search: '&wallpaper',
  run: async (page) => {
    await page.evaluate(() => {
      localStorage.setItem('nexus.background', JSON.stringify({ pick: 'meadow', strength: 'normal', motion: false, coloured: true }))
      sessionStorage.setItem('keeps', '1')
    })
    await page.reload()
    await page.locator('html[data-ready]').waitFor()
    await page.locator('html[data-art=meadow] canvas:not(.opacity-0)').waitFor()
    await page.waitForTimeout(1000)
  },
})

export default {
  start: { search: '&wallpaper' },
  empty: { world: 'empty', search: '&wallpaper' },
  // Dots behind the message box, and what is left of them under it.
  art: {
    settings: { seeThrough: 70 },
    search: '&wallpaper',
    run: async (page) => {
      await page.evaluate(() => {
        localStorage.setItem('nexus.background', JSON.stringify({ pick: 'lattice', strength: 'bold', motion: false }))
        sessionStorage.setItem('keeps', '1')
      })
      await page.reload()
      await page.locator('html[data-ready]').waitFor()
      await page.locator('main').locator('..').locator('canvas').first().waitFor()
      // A worker draws it.
      await page.waitForTimeout(3000)
    },
  },
  opaque: { settings: { seeThrough: 0 }, search: '&wallpaper' },
  'meadow-opaque': meadow(0),
  'meadow-frost': meadow(40),
  'meadow-glass': meadow(70),
  frost: session,
  glass: { ...session, settings: { seeThrough: 70 } },
  menu: {
    ...session,
    run: async (page) => {
      await session.run!(page)
      await page.getByRole('button', { name: 'New', exact: true }).click()
      await page.getByRole('menu').waitFor()
    },
  },
  // What stays over the text: the message being read, the way to the end, and a tooltip.
  scrolled: { ...over(40) },
  'scrolled-glass': { ...over(70) },
} satisfies Shots
