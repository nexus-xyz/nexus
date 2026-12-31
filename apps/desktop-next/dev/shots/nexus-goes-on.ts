import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const PHONE: [number, number] = [390, 844]
const world = 'nexus-goes-on'
const waits = async (page: Page) => {
  await page.getByText(/^Claude plan used up\. Continues (at|tomorrow at) /).waitFor()
  await page.getByRole('button', { name: 'Continue on Nexus credits' }).waitFor()
}
/** Several ways are a menu of their names, and none of them is chosen before the press. */
const menuOf = (...ways: RegExp[]) => async (page: Page) => {
  await page.getByRole('button', { name: 'Continue now' }).click()
  for (const name of ways) await page.getByRole('menuitem', { name }).waitFor()
  assert.equal(await page.getByRole('menuitem').count(), ways.length)
}
const two = menuOf(/^Claude usage credits$/, /^Nexus credits$/)
const three = menuOf(/^ana@personal\.dev/, /^Claude usage credits$/, /^Nexus credits$/)
const pickWay = async (page: Page) => {
  await three(page)
  await page.getByRole('menuitem', { name: 'Nexus credits' }).click()
  await on(page)
}
/** Not to continue by itself is at the end of the line. */
const off = async (page: Page) => {
  await waits(page)
  await page.getByRole('button', { name: 'More for this limit' }).click()
  await page.getByRole('menuitem', { name: "Don't continue at reset" }).waitFor({ timeout: 4000 })
}
const on = async (page: Page) => {
  await page.getByText(/^On Nexus credits until your plan resets at /).waitFor()
  await page.getByRole('button', { name: 'Continue on Nexus credits' }).waitFor({ state: 'detached' })
}
const press = async (page: Page) => {
  await waits(page)
  await page.getByRole('button', { name: 'Continue on Nexus credits' }).click()
  await on(page)
}
const back = async (page: Page) => {
  await page.getByText('Back on your Claude plan.').waitFor()
}
const picker = async (page: Page) => {
  await on(page)
  await page.getByRole('button', { name: /^Model:/ }).click()
  await page.getByText(/^Until /).first().waitFor()
}
/** The same press in the one place that says who pays, before and after it. */
const offer = async (page: Page) => {
  await waits(page)
  await page.getByRole('button', { name: /^Model:/ }).click()
  await page.getByRole('tab', { name: /^Nexus/ }).click()
  await page.getByText('Nexus credits', { exact: true }).first().waitFor()
}
const pick = async (page: Page) => {
  await offer(page)
  await page.getByRole('option', { name: /Sonnet 5.6/ }).last().click()
  await on(page)
}
/** Nexus could not make one call. */
const broke = async (page: Page) => {
  await page.getByText(/^Claude plan used up\. Continues /).waitFor()
  await page.waitForLoadState('networkidle')
  if (await page.getByRole('button', { name: 'Continue on Nexus credits' }).count()) throw new Error('Nexus is offered with no credits left')
}
/** An organization with a key gets that button instead. */
const key = async (page: Page) => {
  await page.getByRole('button', { name: "Continue on your organization's key" }).waitFor()
  if (await page.getByRole('button', { name: 'Continue on Nexus credits' }).count()) throw new Error('Nexus is offered beside a key')
}

export default {
  waits: { world, path: '/session/cs_waits', run: waits },
  'waits-phone': { world, path: '/session/cs_waits', size: PHONE, run: waits },
  two: { world, path: '/session/cs_credits', run: two },
  three: { world: 'nexus-goes-on-ways', path: '/session/cs_credits', run: three },
  'three-phone': { world: 'nexus-goes-on-ways', path: '/session/cs_credits', size: PHONE, run: three },
  'three-pick': { world: 'nexus-goes-on-ways', path: '/session/cs_credits', run: pickWay },
  off: { world, path: '/session/cs_waits', run: off },
  press: { world, path: '/session/cs_waits', run: press },
  on: { world, path: '/session/cs_nexus', run: on },
  'on-phone': { world, path: '/session/cs_nexus', size: PHONE, run: on },
  picker: { world, path: '/session/cs_nexus', run: picker },
  offer: { world, path: '/session/cs_waits', run: offer },
  pick: { world, path: '/session/cs_waits', run: pick },
  broke: { world: 'nexus-goes-on-broke', path: '/session/cs_waits', run: broke },
  back: { world: 'nexus-goes-on-back', path: '/session/cs_back', run: back },
  'back-phone': { world: 'nexus-goes-on-back', path: '/session/cs_back', size: PHONE, run: back },
  key: { world: 'plan-then-key', path: '/session/cs_waits', run: key },
} satisfies Shots
