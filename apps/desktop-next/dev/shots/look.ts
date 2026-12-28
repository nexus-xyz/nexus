import type { Shots } from './shots'

export default {
  fit: {
    path: '/session/cs_login',
    settings: { width: 'fit', reduceMotion: true },
    run: async (page) => {
      await page.getByText('All 48 tests pass.').waitFor()
      await page.locator('html[data-width="fit"][data-reduce-motion]').waitFor()
    },
  },
} satisfies Shots
