import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import { open } from './picker'
import type { Shots } from './shots'

const search = (page: Page) => page.getByRole('combobox', { name: 'Search models' })
const click = {
  world: 'accounts-four',
  run: async (page: Page) => {
    // Open with the keyboard before the panel loads. The popover can take focus first.
    await page.addInitScript('window.requestIdleCallback = () => 0')
    await page.route(/\/assets\/Panel-.*\.js/, (route) => void setTimeout(() => void route.continue(), 300))
    await page.reload()
    await page.locator('html[data-ready]').waitFor()
    await open(page)
    const input = search(page)
    assert.ok(await input.evaluate((el) => el === document.activeElement), 'Model search did not get focus on open')
    const list = page.getByRole('listbox', { name: 'Models' })
    await list.getByRole('option', { name: /Sonnet/ }).first().click()
    const active = await input.getAttribute('aria-activedescendant')
    await page.keyboard.press('ArrowDown')
    assert.notEqual(await input.getAttribute('aria-activedescendant'), active)
    await page.getByRole('tablist', { name: 'Accounts' }).getByRole('tab').first().click()
    assert.ok(await input.evaluate((el) => el === document.activeElement))
  },
}

const reason = {
  world: 'accounts-leaves',
  path: '/session/cs_leaves',
  run: async (page: Page) => {
    await open(page)
    await search(page).fill('opus')
    const why = page.getByRole('option').getByText(/Start a new one/).first()
    await why.scrollIntoViewIfNeeded()
    assert.ok(await why.evaluate((el) => el.clientWidth > 0 && el.scrollWidth <= el.clientWidth), 'The reason is cut off')
  },
}

const size: [number, number] = [390, 844]
export default {
  click,
  'click-phone': { ...click, size },
  reason,
  'reason-phone': { ...reason, size },
} satisfies Shots
