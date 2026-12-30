import assert from 'node:assert/strict'
import type { Shots } from './shots'
import daily from './daily'
import ide from './ide'

export default {
  background: { ...daily.background, size: [390, 844] },
  started: { ...ide.started, size: [390, 844] },
  clock: {
    world: 'odd',
    path: '/session/cs_command',
    run: async (page) => {
      const line = page.getByRole('log').getByRole('status').filter({ hasText: 'npm run test:watch' })
      await line.waitFor()
      assert.doesNotMatch(await line.innerText(), /\d+:\d+|Esc to stop/)
    },
  },
  standalone: {
    world: 'inbox',
    path: '/session/cs_dark',
    run: async (page) => {
      const log = page.getByRole('log')
      await log.getByRole('button', { name: /Running npm run build/ }).waitFor()
      const status = log.getByRole('status').filter({ hasText: 'npm run build' })
      await status.waitFor()
      assert.ok((await status.boundingBox())!.width <= 1, 'the live announcement repeats the visible command')
      await log.getByText('Esc to stop').waitFor()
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
