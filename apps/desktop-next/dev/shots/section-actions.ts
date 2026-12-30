import assert from 'node:assert/strict'
import type { Shots } from './shots'

const size: [number, number] = [390, 844]

export default {
  folders: {
    path: '/settings?section=projects',
    size,
    run: async (page) => {
      const add = page.getByRole('button', { name: 'Add a folder', exact: true })
      assert.ok(await add.evaluate((button) => button.getBoundingClientRect().right <= innerWidth), 'Keep Add a folder in view')
    },
  },
  timers: {
    world: 'schedules',
    path: '/settings?section=schedules',
    size,
    run: async (page) => {
      const words = page.getByText('Do everything: never asks', { exact: true })
      await words.first().waitFor()
      assert.equal(await words.count(), 2)
      assert.equal(await page.locator('fieldset').getByText('Do everything: never asks').count(), 0, 'Keep the warning with the schedule')
    },
  },
  readers: {
    world: 'external-shares',
    path: '/settings?section=external-shares',
    size,
    run: async (page) => {
      const row = page.getByRole('row').filter({ hasText: 'Press kit' })
      await row.getByRole('button', { name: 'Press kit' }).waitFor()
      assert.ok((await row.innerText()).includes('kim@partner.example'), 'Name the reader at every width')
    },
  },
} satisfies Shots
