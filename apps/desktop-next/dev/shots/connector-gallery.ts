import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const path = '/settings?section=connections'
const rules = '/settings?section=connector-rules'

/** How many tiles stand beside each other in the group with the most, and that nothing runs off the side. */
const columns = async (page: Page, wanted: number, group = 'Available') => {
  await page.getByRole('region', { name: group, exact: true }).getByRole('button', { name: 'Jira', exact: true }).waitFor()
  const seen = await page.evaluate((group) => {
    const tiles = Array.from(document.querySelectorAll(`section[aria-label="${group}"] article`)).map((one) => one.getBoundingClientRect())
    return { columns: new Set(tiles.map((one) => Math.round(one.left))).size, over: document.documentElement.scrollWidth - document.documentElement.clientWidth }
  }, group)
  assert.deepEqual(seen, { columns: wanted, over: 0 })
}

export default {
  wide: { path, run: (page) => columns(page, 3) },
  middle: { path, size: [860, 900], run: (page) => columns(page, 2) },
  phone: { path, size: [390, 844], run: (page) => columns(page, 1) },
  'org-wide': { path: rules, run: (page) => columns(page, 3, 'On') },
  'org-middle': { path: rules, size: [860, 900], run: (page) => columns(page, 2, 'On') },
  'org-phone': { path: rules, size: [390, 844], run: (page) => columns(page, 1, 'On') },
  // Access changes in the drawer, and only after the question. Cancel saves nothing, and Escape goes back to the tile.
  'org-change': {
    path: rules,
    run: async (page) => {
      let saves = 0
      page.on('request', (request) => void (request.method() === 'PUT' && saves++))
      const tile = page.getByRole('button', { name: 'GitHub', exact: true })
      await tile.focus()
      await page.keyboard.press('Enter')
      const drawer = page.getByRole('dialog', { name: 'GitHub', exact: true })
      await drawer.getByRole('combobox', { name: 'Access to GitHub' }).click()
      await page.getByRole('option', { name: 'Off', exact: true }).click()
      const ask = page.getByRole('dialog', { name: 'Change access to GitHub?' })
      await ask.getByRole('button', { name: 'Cancel' }).click()
      await ask.waitFor({ state: 'hidden' })
      assert.equal(saves, 0)
      await page.keyboard.press('Escape')
      await drawer.waitFor({ state: 'hidden' })
      await page.waitForFunction(() => document.activeElement?.textContent === 'GitHub')
      await page.getByRole('region', { name: 'On', exact: true }).getByText('GitHub', { exact: true }).waitFor()
    },
  },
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
