import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The live data of a page: its owner approves it and changes it, a reader sees that it is there.

/** The page's code reads a vote that nobody gave yet (404), and data that waits for its owner (409). */
const refused = 'a status of 4'
const path = '/library?tab=yours&open=page%3Apag_pulse'
const theirs = '/library?tab=shared&open=art_p'
const waits = (page: Page) => page.getByRole('alertdialog', { name: 'Approve the data of this artifact?' })
const sheet = (page: Page) => page.getByRole('dialog', { name: 'Data' })
const review = async (page: Page) => (await waits(page).getByRole('button', { name: 'Review' }).click(), sheet(page).getByText('Needs approval').waitFor())
const fromMenu = async (page: Page, title: string) => {
  await page.getByRole('button', { name: `Actions for ${title}` }).click()
  await page.getByRole('menuitem', { name: 'Data…' }).click()
  await sheet(page).getByText('signups', { exact: true }).waitFor()
}

export default {
  waits: { world: 'page-data', refused, path, run: (page) => waits(page).waitFor() },
  review: { world: 'page-data', refused, path, run: review },
  phone: { world: 'page-data', refused, path, size: [390, 844], run: review },
  edit: { world: 'page-data', refused, path, run: async (page) => (await review(page), await sheet(page).getByRole('button', { name: 'Edit' }).first().click(), page.getByLabel('SQL of signups').waitFor()) },
  remove: { world: 'page-data', refused, path, run: async (page) => (await review(page), await sheet(page).getByRole('button', { name: 'Remove…' }).first().click(), sheet(page).getByRole('button', { name: 'Remove query' }).waitFor()) },
  rows: { world: 'page-calls', refused, path, run: async (page) => (await fromMenu(page, 'Sign-ups'), await sheet(page).getByRole('button', { name: 'Show rows' }).click(), sheet(page).getByText('The first 5 of 6 rows').waitFor()) },
  reader: { world: 'page-calls', refused, path: theirs, run: (page) => fromMenu(page, 'Sign-ups of Ana') },
} satisfies Shots
