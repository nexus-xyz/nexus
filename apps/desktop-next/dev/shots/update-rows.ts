import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const update = (read: boolean) => ({
  run: async (page: Page) => {
    const at = '2026-12-01T12:00:00Z'
    const item = { id: 'ntf_2', kind: 'activity.update', group: 'activity', subjectText: 'The report is ready', createdAt: at, updatedAt: at, readAt: read ? at : null, subject: { type: 'organization', id: 'org_acme' }, sources: [], count: 1 }
    await page.route((url) => url.pathname.endsWith('/v1/notifications'), (route) => route.fulfill({ json: { items: [item] } }))
    await page.route((url) => url.pathname.endsWith('/v1/notifications/ntf_2/read'), (route) => {
      item.readAt = at
      return route.fulfill({ status: 204 })
    })
    await page.evaluate(() => void (location.hash = '/inbox?view=updates'))
    const row = page.getByRole('listitem').filter({ hasText: item.subjectText }).last()
    await row.hover()
    if (!read) {
      const time = await row.locator('time').boundingBox()
      assert.ok(time)
      await page.mouse.click(time.x + time.width / 2, time.y + time.height / 2)
      await row.getByRole('button', { name: 'Mark read' }).waitFor({ state: 'detached' })
    }
    assert.equal(await row.getByRole('button', { name: /The report is ready/ }).count(), 0)
    await row.getByRole('button', { name: 'Done' }).click({ trial: true })
  },
})

const size: [number, number] = [390, 844]
export default {
  read: update(true),
  'read-phone': { ...update(true), size },
  unread: update(false),
  'unread-phone': { ...update(false), size },
} satisfies Shots
