import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const PHONE: [number, number] = [390, 844]
const BUTTON = 'Continue on Claude usage credits'
const waits = async (page: Page) => {
  await page.getByText('Your Claude plan is used up. This session continues by itself').waitFor()
  await page.getByRole('button', { name: BUTTON }).waitFor()
  // It would spend the credits without a word about them.
  if (await page.getByRole('button', { name: 'Continue now' }).count()) throw new Error('Continue now is offered')
}
const both = async (page: Page) => {
  await waits(page)
  await page.getByRole('button', { name: "Continue on Acme's API key" }).waitFor()
}
const whole = async (page: Page) => {
  await page.getByText('Your Claude plan is used up. What you send now goes').waitFor()
  await page.getByRole('button', { name: BUTTON }).waitFor()
}
const paid = async (page: Page) => {
  await page.getByText('Your Claude usage credits pay until').waitFor()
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
  await page.getByText('Credits until').first().waitFor()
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
