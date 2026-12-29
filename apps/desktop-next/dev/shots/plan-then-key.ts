import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const PHONE: [number, number] = [390, 844]
const waits = async (page: Page) => {
  await page.getByText('It continues by itself').waitFor()
  await page.getByRole('button', { name: "Continue on Acme's API key" }).waitFor()
}
/** The picker, at the one place that says who pays. */
const picks = async (page: Page) => {
  await waits(page)
  await page.getByRole('button', { name: /^Model:/ }).click()
  await page.getByRole('tab', { name: /Acme's API key/ }).click()
  await page.getByText('This session goes on with it now.').waitFor()
  await page.getByRole('option').first().waitFor()
}
const onKey = async (page: Page) => {
  await page.getByText("Your organization's key pays until").waitFor()
  // The session did not stop, so nothing asks the person to do anything.
  await page.getByRole('button', { name: "Continue on Acme's API key" }).waitFor({ state: 'detached' })
}
const back = async (page: Page) => void (await page.getByText('Your Claude plan pays again.').waitFor())

/** The press, from the row and from the picker: the session goes on, and the row is gone. */
const press = async (page: Page) => {
  await waits(page)
  await page.getByRole('button', { name: "Continue on Acme's API key" }).click()
  await onKey(page)
  await page.getByText('It continues by itself').waitFor({ state: 'detached' })
}
const pickPress = async (page: Page) => {
  await picks(page)
  await page.getByRole('option').first().click()
  await onKey(page)
  await page.getByText('Continue where you left off.').waitFor()
}

export default {
  waits: { world: 'plan-then-key', path: '/session/cs_waits', run: waits },
  'waits-phone': { world: 'plan-then-key', path: '/session/cs_waits', size: PHONE, run: waits },
  picker: { world: 'plan-then-key', path: '/session/cs_waits', run: picks },
  'picker-phone': { world: 'plan-then-key', path: '/session/cs_waits', size: PHONE, run: picks },
  key: { world: 'plan-then-key', path: '/session/cs_key', run: onKey },
  'key-phone': { world: 'plan-then-key', path: '/session/cs_key', size: PHONE, run: onKey },
  press: { world: 'plan-then-key', path: '/session/cs_waits', run: press },
  'picker-press': { world: 'plan-then-key', path: '/session/cs_waits', run: pickPress },
  back: { world: 'plan-then-key-back', path: '/session/cs_back', run: back },
  'back-phone': { world: 'plan-then-key-back', path: '/session/cs_back', size: PHONE, run: back },
} satisfies Shots
