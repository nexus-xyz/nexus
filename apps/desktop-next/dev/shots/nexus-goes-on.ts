import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const PHONE: [number, number] = [390, 844]
const world = 'nexus-goes-on'
const waits = async (page: Page) => {
  await page.getByText('It uses Nexus credits until your plan resets.').waitFor()
  await page.getByRole('button', { name: 'Continue with Nexus' }).waitFor()
}
const credits = async (page: Page) => {
  await waits(page)
  await page.getByRole('button', { name: 'Continue on Claude usage credits' }).waitFor()
}
const on = async (page: Page) => {
  await page.getByText('Nexus goes on with this on credits until').waitFor()
  await page.getByRole('button', { name: 'Continue with Nexus' }).waitFor({ state: 'detached' })
}
const press = async (page: Page) => {
  await waits(page)
  await page.getByRole('button', { name: 'Continue with Nexus' }).click()
  await on(page)
}
const back = async (page: Page) => {
  await page.getByText('Your Claude plan pays again, and Claude Code goes on').waitFor()
}
const picker = async (page: Page) => {
  await on(page)
  await page.getByRole('button', { name: /^Model:/ }).click()
  await page.getByText('Credits until').first().waitFor()
}
/** The same press in the one place that says who pays, before and after it. */
const offer = async (page: Page) => {
  await waits(page)
  await page.getByRole('button', { name: /^Model:/ }).click()
  await page.getByRole('tab', { name: /^Nexus/ }).click()
  await page.getByText('Nexus goes on now, on credits').waitFor()
}
const pick = async (page: Page) => {
  await offer(page)
  await page.getByRole('option', { name: /Sonnet 5.6/ }).last().click()
  await on(page)
}
/** Nexus could not make one call. */
const broke = async (page: Page) => {
  await page.getByText('It continues by itself').waitFor()
  await page.waitForLoadState('networkidle')
  if (await page.getByRole('button', { name: 'Continue with Nexus' }).count()) throw new Error('Nexus is offered with no credits left')
}
/** An organization with a key gets that button instead. */
const key = async (page: Page) => {
  await page.getByRole('button', { name: "Continue on Acme's API key" }).waitFor()
  if (await page.getByRole('button', { name: 'Continue with Nexus' }).count()) throw new Error('Nexus is offered beside a key')
}

export default {
  waits: { world, path: '/session/cs_waits', run: waits },
  'waits-phone': { world, path: '/session/cs_waits', size: PHONE, run: waits },
  credits: { world, path: '/session/cs_credits', run: credits },
  'credits-phone': { world, path: '/session/cs_credits', size: PHONE, run: credits },
  press: { world, path: '/session/cs_waits', run: press },
  on: { world, path: '/session/cs_nexus', run: on },
  'on-phone': { world, path: '/session/cs_nexus', size: PHONE, run: on },
  picker: { world, path: '/session/cs_nexus', run: picker },
  offer: { world, path: '/session/cs_waits', run: offer },
  pick: { world, path: '/session/cs_waits', run: pick },
  broke: { world: 'nexus-goes-on-broke', path: '/session/cs_waits', run: broke },
  back: { world, path: '/session/cs_back', run: back },
  key: { world: 'plan-then-key', path: '/session/cs_waits', run: key },
} satisfies Shots
