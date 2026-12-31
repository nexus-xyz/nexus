import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const month = (page: Page, words: string) => page.getByRole('region', { name: 'Free month' }).getByText(words).waitFor()
const phone: [number, number] = [390, 844]
const offered = { world: 'month-offered', path: '/settings?section=billing', run: (page: Page) => month(page, 'Cancel before that day and you pay nothing.') }
const given = { world: 'month-running', path: '/settings?section=billing', run: (page: Page) => month(page, 'Your month of Plus has started') }
const gives = { world: 'month-gives', path: '/settings?section=referrals', run: (page: Page) => page.getByRole('heading', { name: 'Give a month, get a month' }).waitFor() }
const waits = { world: 'month-waiting', path: '/settings?section=referrals', run: (page: Page) => page.getByText('Your free month of Plus is waiting').waitFor() }
/** The press moves to the person's own space, at Billing. */
const opens = {
  ...waits,
  run: async (page: Page) => {
    await page.getByRole('button', { name: 'Open Billing' }).click()
    await offered.run(page)
    if (!page.url().includes('billing')) throw new Error(`Billing is not the page: ${page.url()}`)
  },
}

export default {
  'month-waits': waits,
  'month-waits-phone': { ...waits, size: phone },
  'month-waits-opens': opens,
  'month-waits-opens-phone': { ...opens, size: phone },
  'month-saved': { ...waits, world: 'month-saved', run: (page) => page.getByText('You can start it from').waitFor() },
  gives,
  'gives-phone': { ...gives, size: phone },
  'month-offered': offered,
  'month-offered-phone': { ...offered, size: phone },
  'month-given': given,
  'month-given-phone': { ...given, size: phone },
  /** From the offer to the month, with Stripe's page between them. */
  'month-starts': {
    ...offered,
    run: async (page) => {
      await page.getByRole('button', { name: 'Add card and start' }).click()
      await page.getByText('Your month of Plus has started').waitFor({ timeout: 20_000 })
    },
  },
  'month-none-left': {
    world: 'month-none-left',
    path: '/settings?section=referrals',
    run: async (page) => {
      await page.getByText('You gave all 12 of your free months this year.').waitFor()
      if (await page.getByText('% off their').count()) throw new Error('The older offer is still promised')
    },
  },
  phone: {
    path: '/settings?section=referrals',
    size: [390, 844],
    run: async (page) => {
      await page.getByRole('button', { name: 'Redeem' }).scrollIntoViewIfNeeded()
    },
  },
} satisfies Shots
