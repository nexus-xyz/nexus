import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Asking for a connector that is off for a member, and answering it.

const mine = '/settings?section=connections'
const theirs = '/settings?section=connector-rules'
const form = async (page: Page) => {
  await page.getByRole('button', { name: 'Ask an admin for Stripe' }).click()
  await page.getByRole('dialog', { name: 'Ask to use Stripe' }).waitFor()
}
const send = async (page: Page) => {
  await form(page)
  await page.getByLabel('Why').fill('To answer refund questions from customers.')
  await page.getByRole('button', { name: 'Send request' }).click()
  await page.getByRole('dialog').waitFor({ state: 'hidden' })
  // The tile says that it was asked. The drawer says when, for whom and what comes next.
  await page.getByText('Asked', { exact: true }).waitFor()
  await page.getByRole('button', { name: 'Stripe', exact: true }).click()
  await page.getByRole('dialog', { name: 'Stripe' }).getByText('An owner or admin decides', { exact: false }).waitFor()
}
const waiting = (page: Page) => page.getByRole('region', { name: /^Requests/ }).getByText('Stripe · for Core').waitFor()

export default {
  form: { world: 'member', path: mine, run: form },
  asked: { world: 'member', path: mine, run: send },
  'asked-narrow': { world: 'member', path: mine, size: [390, 900], run: send },
  admin: { path: theirs, run: waiting },
  'admin-narrow': { path: theirs, size: [390, 900], run: waiting },
  approve: {
    path: theirs,
    run: async (page) => {
      await waiting(page)
      await page.getByRole('button', { name: 'Approve for Core' }).click()
      await page.getByText('Stripe is on for Core.', { exact: true }).waitFor()
      await page.getByRole('region', { name: 'Decided requests' }).getByText('Stripe · for Core').waitFor()
    },
  },
  decline: {
    path: theirs,
    run: async (page) => {
      await waiting(page)
      await page.getByRole('button', { name: 'Decline the request for Stripe' }).click()
      await page.getByText('Declined the request for Stripe.').waitFor()
    },
  },
} satisfies Shots
