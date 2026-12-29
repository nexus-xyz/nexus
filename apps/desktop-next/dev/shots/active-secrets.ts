import type { Shots } from './shots'

const path = '/session/cs_login'
const search = '&secrets'
const open = async (page: Parameters<NonNullable<Shots[string]['run']>>[0]) => {
  await page.getByRole('button', { name: 'Active secrets' }).click()
  await page.getByText('DATABASE_URL').waitFor()
}

export default {
  // Only the key in the bar, while a secret is active.
  bar: { path, search, run: (page) => page.getByRole('button', { name: 'Active secrets' }).waitFor() },
  menu: { path, search, run: open },
  failed: {
    path,
    search: `${search}=fail`,
    run: async (page) => {
      await open(page)
      await page.getByRole('button', { name: 'Revoke DATABASE_URL' }).click()
      await page.getByRole('alert').filter({ hasText: "Couldn't revoke." }).waitFor()
    },
  },
  narrow: { path, search, size: [1050, 640], run: open },
} satisfies Shots
