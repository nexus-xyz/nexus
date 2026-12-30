import type { Shots } from './shots'

const all = { path: '/gallery', run: (page) => page.getByText('Type scale').first().waitFor() } satisfies Shots[string]
export default {
  all: { ...all, size: [1400, 3200] },
  // A card with a head and a foot: its body scrolls between them, and a line comes under the head.
  'hover-frame': {
    path: '/gallery',
    run: async (page) => {
      await page.getByText('Type scale').first().waitFor()
      const rest = page.getByText('And here, for a card with a head and a foot').first()
      await rest.scrollIntoViewIfNeeded()
      await rest.hover()
      const body = page.locator('[data-frame] .scroll-y').first()
      await body.waitFor()
      await body.evaluate((one) => one.scrollTo(0, 60))
      await page.getByRole('dialog').getByRole('button', { name: 'Open pull request' }).waitFor()
    },
  },
} satisfies Shots
