import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const path = '/settings?section=connections'

/** How many tiles stand beside each other in the group with the most, and that nothing runs off the side. */
const columns = async (page: Page, wanted: number) => {
  await page.getByRole('region', { name: 'Available' }).getByRole('button', { name: 'Jira', exact: true }).waitFor()
  const seen = await page.evaluate(() => {
    const tiles = Array.from(document.querySelectorAll('section[aria-label="Available"] article')).map((one) => one.getBoundingClientRect())
    return { columns: new Set(tiles.map((one) => Math.round(one.left))).size, over: document.documentElement.scrollWidth - document.documentElement.clientWidth }
  })
  assert.deepEqual(seen, { columns: wanted, over: 0 })
}

export default {
  wide: { path, run: (page) => columns(page, 3) },
  middle: { path, size: [860, 900], run: (page) => columns(page, 2) },
  phone: { path, size: [390, 844], run: (page) => columns(page, 1) },
  // Escape closes the drawer: the search stays, the page stays where it was, and the keyboard is back on the tile.
  back: {
    path,
    size: [860, 600],
    run: async (page) => {
      const search = page.getByLabel('Search connectors')
      await search.fill('e')
      const tile = page.getByRole('button', { name: 'Sentry', exact: true })
      await tile.scrollIntoViewIfNeeded()
      const top = async () => Math.round((await tile.boundingBox())!.y)
      const before = await top()
      await tile.focus()
      await page.keyboard.press('Enter')
      const drawer = page.getByRole('dialog', { name: 'Sentry' })
      await drawer.waitFor()
      await page.keyboard.press('Escape')
      await drawer.waitFor({ state: 'hidden' })
      await page.waitForFunction(() => document.activeElement?.textContent === 'Sentry')
      assert.equal(await search.inputValue(), 'e')
      assert.equal(await top(), before)
    },
  },
} satisfies Shots
