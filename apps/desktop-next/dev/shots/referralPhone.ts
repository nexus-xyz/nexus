import type { Shots } from './shots'

export default {
  phone: {
    path: '/settings?section=referrals',
    size: [390, 844],
    run: async (page) => {
      await page.getByRole('button', { name: 'Redeem' }).scrollIntoViewIfNeeded()
    },
  },
} satisfies Shots
