import assert from 'node:assert/strict'
import type { Shots } from './shots'

export default {
  clock: {
    world: 'odd',
    path: '/session/cs_command',
    run: async (page) => {
      const line = page.getByRole('log').getByRole('status').filter({ hasText: 'npm run test:watch' })
      await line.waitFor()
      assert.doesNotMatch(await line.innerText(), /\d+:\d+|Esc to stop/)
    },
  },
  expanded: {
    path: '/session/cs_dark',
    run: async (page) => {
      const log = page.getByRole('log')
      const move = log.getByRole('button', { name: 'Move to background' })
      await move.waitFor()
      await log.getByRole('button', { name: /^Explored/ }).click()
      await log.getByRole('button', { name: /Running npm run build/ }).waitFor()
      assert.equal(await move.count(), 1)
    },
  },
} satisfies Shots
