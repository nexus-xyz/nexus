import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const PHONE: [number, number] = [390, 844]
const BUTTON = 'Continue on Claude usage credits'
const waits = async (page: Page) => {
  await page.getByText(/^Claude plan used up\. Continues /).waitFor()
  await page.getByRole('button', { name: BUTTON }).waitFor()
  // It would spend the credits without a word about them.
  if (await page.getByRole('button', { name: 'Continue now' }).count()) throw new Error('Continue now is offered')
}
const both = async (page: Page) => {
  await page.getByText(/^Claude plan used up\. Continues /).waitFor()
  await page.getByRole('button', { name: 'Continue now' }).click()
  for (const name of ["Your organization's key", 'Claude usage credits']) await page.getByRole('menuitem', { name, exact: true }).waitFor()
}
const whole = async (page: Page) => {
  await page.getByText(/^Claude plan used up\. Resets /).waitFor()
  await page.getByRole('button', { name: BUTTON }).waitFor()
}
const paid = async (page: Page) => {
  await page.getByText(/^On Claude usage credits until your plan resets /).waitFor()
  await page.getByRole('button', { name: BUTTON }).waitFor({ state: 'detached' })
}
const press = async (page: Page) => {
  await waits(page)
  await page.getByRole('button', { name: BUTTON }).click()
  await paid(page)
}
/** The one place that says who pays. */
const picker = async (page: Page) => {
  await paid(page)
  await page.getByRole('button', { name: /^Model:/ }).click()
  await page.getByText(/^Until /).first().waitFor()
}

export default {
  waits: { world: 'plan-credits', path: '/session/cs_cut', run: waits },
  'waits-phone': { world: 'plan-credits', path: '/session/cs_cut', size: PHONE, run: waits },
  both: { world: 'plan-credits-key', path: '/session/cs_cut', run: both },
  'both-phone': { world: 'plan-credits-key', path: '/session/cs_cut', size: PHONE, run: both },
  whole: { world: 'plan-credits', path: '/session/cs_whole', run: whole },
  press: { world: 'plan-credits', path: '/session/cs_cut', run: press },
  paid: { world: 'plan-credits', path: '/session/cs_paid', run: paid },
  'paid-phone': { world: 'plan-credits', path: '/session/cs_paid', size: PHONE, run: paid },
  picker: { world: 'plan-credits', path: '/session/cs_paid', run: picker },
} satisfies Shots
