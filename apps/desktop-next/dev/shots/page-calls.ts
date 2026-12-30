import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// What the code of a page asks its reader. The page first reads its reader's vote, and there is none yet: 404.

const world = 'page-calls'
const path = '/library?tab=yours&open=page%3Apag_pulse'
export const inside = (page: Page) => page.frameLocator('iframe:not([aria-hidden=true])')
const press = async (page: Page, name: string) => {
  await inside(page).getByText('6 weeks').waitFor()
  await inside(page).getByRole('button', { name }).click()
}
const asksAi = async (page: Page) => (await press(page, 'Summarize'), page.getByRole('alertdialog', { name: 'Let this artifact use AI?' }).waitFor())

export default {
  ai: { world, refused: '404', path, run: asksAi },
  shared: { world, refused: '404', path, run: async (page) => (await press(page, 'Vote for this page'), page.getByRole('alertdialog', { name: 'Let this artifact save shared data?' }).waitFor()) },
  answered: { world, refused: '404', path, run: async (page) => (await asksAi(page), await page.getByRole('button', { name: 'Allow', exact: true }).click(), inside(page).getByText('Sign-ups grow by about 17% a week').waitFor()) },
  phone: { world, refused: '404', path, size: [390, 844], run: asksAi },
} satisfies Shots
