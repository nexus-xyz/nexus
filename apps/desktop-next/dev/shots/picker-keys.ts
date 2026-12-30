import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const session = {
  path: '/library',
  run: async (page: Page) => {
    await page.getByRole('button', { name: 'Actions for Spend dashboard' }).click()
    await page.getByRole('menuitem', { name: 'Add to a session…' }).click()
    const search = page.getByLabel('Search sessions')
    await search.fill('no such session')
    await page.getByText('No session matches.').waitFor()
    await search.press('Enter')
    await search.fill('date library')
    const active = () => search.evaluate((field) => document.getElementById(field.getAttribute('aria-activedescendant') ?? '')?.textContent)
    assert.equal(await active(), 'Pick a date library')
    await search.press('ArrowUp')
    assert.equal(await active(), 'New session')
    await search.press('ArrowDown')
    assert.equal(await active(), 'Pick a date library')
  },
}

export default {
  session,
  'session-phone': { ...session, size: [390, 844] },
  attach: {
    ...session,
    run: async (page) => {
      await session.run(page)
      await page.keyboard.press('Enter')
      await page.waitForURL(/session\/cs_dates/)
      await page.getByRole('list', { name: 'Referenced artifacts' }).getByText('Spend dashboard').waitFor()
    },
  },
} satisfies Shots
