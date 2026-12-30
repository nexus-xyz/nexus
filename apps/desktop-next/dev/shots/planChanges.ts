import type { Page } from 'playwright-core'
import type { Shots } from './shots'
import settings from './settings'

const path = '/settings?section=billing'
const dialog = (page: Page) => page.getByRole('dialog').or(page.getByRole('alertdialog'))

const price = (seats: boolean) => ({
  path,
  run: async (page: Page) => {
    if (seats) await page.getByLabel('Number of seats').fill('4')
    await page.getByRole('button', { name: seats ? 'Review' : 'Switch to Teams Max', exact: true }).click()
    const ask = dialog(page)
    await ask.getByRole('button', { name: 'Confirm' }).waitFor()
    await ask.getByRole('button', { name: 'Cancel' }).click()
    await ask.waitFor({ state: 'hidden' })
    const card = page.getByRole('region', { name: seats ? 'Seats' : 'Plan', exact: true })
    if (await card.getByText('Saved', { exact: true }).count()) throw new Error('A price preview is not a save')
  },
})

const cancel = {
  path,
  run: async (page: Page) => {
    await page.route('**/v1/billing/plan/change', () => {})
    const button = page.getByRole('button', { name: 'Cancel plan' })
    await Promise.all([page.waitForRequest('**/v1/billing/plan/change'), button.click()])
    if (await button.isEnabled()) throw new Error('Expected one cancellation preview at a time')
  },
}

const seats = {
  path: '/settings?section=appearance',
  refused: '400',
  run: async (page: Page) => {
    await page.route('**/v1/orgs/seats', (route) => route.fulfill({ status: 400, json: { error: { message: 'Try later.' } } }))
    await page.evaluate(() => { location.hash = '/settings?section=billing' })
    const again = page.getByRole('region', { name: 'Seats', exact: true }).getByRole('button', { name: 'Try again' })
    await again.scrollIntoViewIfNeeded()
    await page.unroute('**/v1/orgs/seats')
    await again.click()
    await page.getByLabel('Number of seats').waitFor()
  },
}
const keep = {
  ...settings['plan-keep-asks'],
  run: async (page: Page) => {
    await settings['plan-keep-asks'].run(page)
    if (!await dialog(page).getByRole('button', { name: 'Not now' }).count()) throw new Error('Expected Not now beside Keep my plan')
  },
}

export default {
  change: price(false),
  number: price(true),
  cancel,
  seats,
  keep,
  'change-phone': { ...price(false), size: [390, 844] },
  'number-phone': { ...price(true), size: [390, 844] },
  'cancel-phone': { ...cancel, size: [390, 844] },
  'seats-phone': { ...seats, size: [390, 844] },
  'keep-phone': { ...keep, size: [390, 844] },
} satisfies Shots
