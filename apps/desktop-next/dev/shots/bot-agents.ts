import assert from 'node:assert/strict'
import type { Shots } from './shots'

const at = { world: 'bot-agents', path: '/bot/bot_shepherd?tab=chat' }

export default {
  all: {
    ...at,
    run: async (page) => {
      const group = page.getByRole('region', { name: '5 sub-agents' })
      await group.scrollIntoViewIfNeeded()
      assert.equal(await group.getByRole('button').count(), 5)
      const last = group.getByRole('button', { name: /^Read labels/ })
      await last.click()
      assert.equal(await last.getAttribute('aria-expanded'), 'true')
    },
  },
  state: {
    ...at,
    run: async (page) => {
      const group = page.getByRole('region', { name: '5 sub-agents' })
      await group.scrollIntoViewIfNeeded()
      assert.ok(await group.getByRole('button', { name: /Check builds.*Failed/ }).isVisible())
      assert.ok(await group.getByRole('button', { name: /Read reviews.*Completed/ }).isVisible())
    },
  },
} satisfies Shots
