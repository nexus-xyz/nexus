import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import settings from './settings'
import type { Shots } from './shots'

const billing = {
  ...settings.managers,
  run: async (page: Page) => {
    await settings.managers.run(page)
    await page.getByText('No billing access').waitFor()
    assert.ok(await page.getByText(/^Admins you allow can change/).isVisible())
  },
}
const activity = {
  path: '/settings?section=audit',
  run: async (page: Page) => {
    const change = page.getByRole('button', { name: 'Member role changed', exact: true }).first()
    await change.waitFor()
    await page.getByText(/Nexus app/).first().waitFor()
    await page.getByText(/\(API key\)/).first().waitFor()
    assert.equal(await page.getByText(/Nexus UI session|\(\)/).count(), 0)
  },
}
const details = {
  ...activity,
  run: async (page: Page) => {
    await page.getByRole('button', { name: 'Member role changed', exact: true }).nth(1).click()
    const dialog = page.getByRole('dialog')
    await dialog.getByText('What changed').waitFor()
    await dialog.getByText('Nexus app', { exact: true }).waitFor()
    assert.doesNotMatch(await dialog.innerText(), /Nexus UI session|\(\)/)
  },
}
const size: [number, number] = [390, 844]
export default {
  billing, 'billing-phone': { ...billing, size },
  activity, 'activity-phone': { ...activity, size },
  details, 'details-phone': { ...details, size },
} satisfies Shots
