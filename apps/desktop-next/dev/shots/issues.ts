import assert from 'node:assert/strict'
import type { Shots } from './shots'

export default {
  narrow: {
    path: '/issues',
    size: [390, 800],
    run: async (page) => {
      const titles = page.getByTitle('Open in Linear').locator('span[title]')
      await titles.first().waitFor()
      for (const title of await titles.all()) {
        assert.ok(await title.evaluate((el) => el.scrollWidth <= el.clientWidth && el.scrollHeight <= el.clientHeight), 'Show the full issue title beside Start')
      }
    },
  },
} satisfies Shots
