import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

async function switcher(page: Page) {
  const trigger = page.getByRole('button', { name: /^Switch organization/ })
  await trigger.press('ArrowDown')
  const items = page.getByRole('menuitemcheckbox')
  await items.first().waitFor()
  const selected = page.locator('[role=radiogroup][aria-label="Whose settings"] [aria-checked=true]')
  assert.equal(await selected.textContent(), 'You', 'Opening the menu changed the settings page')
  await page.keyboard.press('ArrowDown')
  await items.and(page.locator(':focus')).waitFor()
  assert.equal(await selected.textContent(), 'You', 'Moving in the menu changed the settings page')
}

const appearance = { path: '/settings?section=appearance', run: switcher }
export default {
  organization: appearance,
  personal: { ...appearance, world: 'personal' },
  'organization-phone': {
    ...appearance,
    size: [390, 844],
    run: async (page) => {
      await page.getByRole('button', { name: /sidebar/i }).first().click()
      await switcher(page)
    },
  },
  radios: {
    ...appearance,
    run: async (page) => {
      await page.getByRole('radio', { name: 'You', checked: true }).press('ArrowRight')
      await page.getByRole('radio', { name: 'Acme', checked: true }).and(page.locator(':focus')).waitFor()
    },
  },
} satisfies Shots
