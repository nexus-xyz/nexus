import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const at = { world: 'inbox-questions', path: '/inbox' }
const card = (page: Page) => page.getByRole('group', { name: 'How should the old uploads move?' })

async function reply(page: Page) {
  const group = card(page)
  await group.getByRole('button', { name: 'Reply' }).click()
  const field = group.getByRole('textbox')
  await field.waitFor()
  return field
}

async function restored(page: Page) {
  const group = card(page)
  await group.getByRole('button', { name: 'Skip' }).waitFor()
  await group.getByRole('button', { name: /A few each hour/ }).waitFor()
  await group.getByRole('button', { name: 'Reply' }).and(page.locator(':focus')).waitFor()
}

export default {
  cancel: {
    ...at,
    run: async (page) => {
      const field = await reply(page)
      await field.fill('Some tonight')
      await field.press('Escape')
      assert.equal(await field.inputValue(), 'Some tonight')
      const cancel = card(page).getByRole('button', { name: 'Cancel' })
      assert.ok(await cancel.isVisible())
      await cancel.click()
      await restored(page)
      const again = await reply(page)
      assert.equal(await again.inputValue(), '')
    },
  },
  escape: {
    ...at,
    run: async (page) => {
      const field = await reply(page)
      await field.press('Escape')
      await restored(page)
    },
  },
} satisfies Shots
