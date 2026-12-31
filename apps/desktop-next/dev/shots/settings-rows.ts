import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const audit = {
  refused: 'status of 500',
  path: '/settings?section=audit',
  run: async (page: Page) => {
    await page.route('**/v1/audit/export.csv*', (route) => route.fulfill({ status: 500, json: { error: { message: 'Try later.' } } }))
    const download = page.getByRole('button', { name: 'Download CSV' })
    await download.click()
    const problem = page.getByText(/The CSV didn't download/)
    await problem.waitFor()
    assert.ok(await problem.evaluate((el) => !!el.closest('[role=alert]')))
    await page.getByRole('combobox', { name: 'Time range' }).click()
    await page.getByRole('option', { name: 'Last 7 days' }).click()
    await problem.waitFor({ state: 'detached' })
    await download.click()
    await problem.waitFor()
  },
}
const name = {
  refused: 'status of 500',
  path: '/settings?section=general',
  run: async (page: Page) => {
    await page.route('**/v1/orgs/profile', (route) => route.fulfill({ status: 500, json: { error: { message: 'Try later.' } } }))
    await page.getByRole('textbox', { name: 'Organization name' }).fill('Acme Labs')
    await page.getByRole('button', { name: 'Save organization name' }).click()
    const result = page.getByRole('status').filter({ hasText: 'Not saved' })
    await result.waitFor()
    assert.ok(await result.evaluate((el) => !!el.closest('[data-card] > *')?.querySelector('input[aria-label="Organization name"]')))
  },
}
const size: [number, number] = [390, 844]
export default {
  audit,
  'audit-phone': { ...audit, size },
  name,
  'name-phone': { ...name, size },
} satisfies Shots
