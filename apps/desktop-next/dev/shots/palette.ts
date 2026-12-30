import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const open = async (page: Page, text = '') => {
  await page.getByRole('button', { name: /^Limit sign-ups/ }).first().waitFor()
  await page.keyboard.press('Control+k')
  const field = page.getByRole('combobox', { name: 'Search or jump to' })
  await field.fill(text)
  return { field, list: page.getByRole('listbox', { name: 'Results' }) }
}

export default {
  open: {
    run: async (page) => {
      const { list } = await open(page)
      await list.getByRole('option', { name: /^New session/ }).first().waitFor()
    },
  },
  // Another session arrives above the choice the person made with Tab.
  late: {
    path: '/session/cs_dark',
    run: async (page) => {
      const settings = page.getByRole('option', { name: /^Settings/, selected: true })
      await page.route('**/v1/search?*', async (route) => {
        await settings.waitFor()
        await route.fulfill({ json: { groups: [{ label: 'Sessions', results: [{ entity: 'session', id: 'cs_more', title: 'Theme notes' }] }] } })
      })
      await page.getByRole('log').waitFor()
      await page.keyboard.press('Control+k')
      const field = page.getByRole('combobox', { name: 'Search or jump to' })
      await field.fill('theme')
      await page.getByRole('option', { name: /Add a dark theme/, selected: true }).waitFor()
      await field.press('Tab')
      await page.getByRole('option', { name: 'Theme notes' }).waitFor()
      assert.ok(await settings.isVisible(), 'a late result took the selection')
    },
  },
  composing: {
    path: '/session/cs_dark',
    run: async (page) => {
      await page.getByRole('log').waitFor()
      await page.keyboard.press('Control+k')
      const field = page.getByRole('combobox', { name: 'Search or jump to' })
      await field.fill('/')
      await page.getByRole('option', { name: /^New session/, selected: true }).waitFor()
      await field.dispatchEvent('keydown', { key: 'Enter', isComposing: true })
      assert.ok(await field.isVisible(), 'Enter closed the palette during composition')
      await field.dispatchEvent('keydown', { key: 'ArrowDown', isComposing: true })
      assert.ok(await page.getByRole('option', { name: /^New session/, selected: true }).isVisible())
    },
  },
  // A long message should not squeeze a title that fits.
  snippet: {
    run: async (page) => {
      const title = 'Plan the offsite'
      const snippet = 'The price for a room includes breakfast, printing the badges, two breaks, lunch and use of the meeting rooms on both days.'
      await page.route('**/v1/search?*', (route) => route.fulfill({ json: { groups: [{ label: 'Sessions', results: [{ entity: 'session', id: 'cs_rooms', title, messageId: 'm_1', snippet: { text: snippet } }] }] } }))
      await page.keyboard.press('Control+k')
      const field = page.getByRole('combobox', { name: 'Search or jump to' })
      await field.fill('badges')
      const result = page.getByRole('option', { name: /Plan the offsite/ })
      await result.getByText(snippet).waitFor()
      assert.ok(await result.getByText(title, { exact: true }).evaluate((el) => el.scrollWidth <= el.clientWidth), 'The snippet squeezed the title')
      assert.ok(await result.getByText(snippet).evaluate((el) => el.clientWidth > 0 && el.scrollWidth > el.clientWidth))
    },
  },
  // Gateway's hits, under what the device has.
  found: {
    run: async (page) => {
      const { list } = await open(page, 'la')
      await list.getByRole('option', { name: /Launch checklist/ }).waitFor()
    },
  },
  // The open session's own actions.
  session: {
    path: '/session/cs_dark',
    run: async (page) => {
      await page.getByRole('log').waitFor()
      await page.keyboard.press('Control+k')
      await page.getByRole('combobox', { name: 'Search or jump to' }).fill('>')
      await page.getByRole('option', { name: /^Archive/ }).waitFor()
    },
  },
  pages: {
    run: async (page) => {
      const { list, field } = await open(page, '/')
      await field.press('Tab')
      await list.getByRole('option', { selected: true }).waitFor()
      await field.fill('/theme')
      await list.getByRole('option', { name: /Appearance|Theme/ }).first().waitFor()
    },
  },
  nothing: { run: async (page) => void (await (await open(page, 'qqqqzz')).field.page().getByText('Nothing matches “qqqqzz”.').waitFor()) },
  /** The same in the cloud: Gateway says which words it found, and the app goes to them. */
  'message-cloud': {
    world: 'older-cloud',
    path: '/session/cs_hello',
    run: async (page) => {
      await page.getByRole('log').getByText('Hi there.').waitFor()
      await page.keyboard.press('Control+k')
      await page.getByRole('combobox', { name: 'Search or jump to' }).fill('place 41 is')
      await page.getByRole('option', { name: /Plan the offsite.*price for place 41 is/ }).click({ timeout: 40_000 })
      const found = page.getByRole('log').getByText('The price for place 41 is 941 euros.')
      await found.waitFor({ timeout: 20_000 })
      await page.waitForFunction(() => (CSS.highlights as unknown as Map<string, unknown>).has('find-here'), undefined, { timeout: 10_000 })
      await page.waitForTimeout(400)
      if (!(await found.evaluate((one) => one.getBoundingClientRect().top > 0 && one.getBoundingClientRect().bottom < innerHeight))) throw new Error('The found words are not on the screen')
    },
  },
  /** Words said long ago: the session opens there, not at its end. */
  message: {
    world: 'older',
    path: '/session/cs_short',
    run: async (page) => {
      await page.getByRole('log').getByText('Hi there.').waitFor()
      await page.keyboard.press('Control+k')
      await page.getByRole('combobox', { name: 'Search or jump to' }).fill('END-37.')
      await page.getByRole('option', { name: /Move every module/ }).click({ timeout: 40_000 })
      const found = page.getByRole('log').getByText('END-37.', { exact: true })
      await found.waitFor({ timeout: 20_000 })
      await page.waitForFunction(() => (CSS.highlights as unknown as Map<string, unknown>).has('find-here'), undefined, { timeout: 10_000 })
      await page.waitForTimeout(400)
      if (!(await found.evaluate((one) => one.getBoundingClientRect().top > 0 && one.getBoundingClientRect().bottom < innerHeight))) throw new Error('The found words are not on the screen')
    },
  },
} satisfies Shots
