import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

async function run(page: Page) {
  const title = 'A spending limit stopped calls for the documentation project while the team was updating the release notes for the next version'
  const at = '2026-12-01T12:00:00Z'
  const note = { id: 'n1', kind: 'usage.hard_stop_reached', group: 'usage_and_billing', subjectText: title, createdAt: at, updatedAt: at, readAt: null, subject: { type: 'organization', id: 'org_acme' }, sources: [], count: 3 }
  await page.route((url) => url.pathname.endsWith('/v1/notifications'), (route) => route.fulfill({ json: { items: [note] } }))
  await page.evaluate(() => void (location.hash = '/inbox?view=updates'))
  const update = page.getByRole('button', { name: /A spending limit stopped calls.*\(3\)/ })
  assert.ok(await update.evaluate((el) => el.scrollWidth <= el.clientWidth && el.scrollHeight <= el.clientHeight), 'Update or count is cut off')
}

export default {
  update: { run },
  'update-phone': { size: [390, 844], run },
} satisfies Shots
