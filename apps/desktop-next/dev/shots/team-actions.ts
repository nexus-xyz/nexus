import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import members from './team-members'
import invites from './invites'
import type { Shots } from './shots'

const team = members.members
const all = {
  path: team.path,
  run: async (page: Page) => {
    const cancel = page.getByRole('button', { name: /Cancel .*new@example.com/ })
    await cancel.click()
    const dialog = page.getByRole('dialog')
    await dialog.getByRole('button', { name: 'Cancel in every team' }).waitFor()
    assert.ok(await dialog.getByRole('button', { name: 'Keep invite' }).isVisible())
    await dialog.getByRole('button', { name: 'Keep invite' }).click()
    await cancel.click()
    await dialog.waitFor()
  },
}
const single = {
  ...team,
  run: async (page: Page) => {
    await team.run(page)
    await page.getByRole('button', { name: /^Cancel invite of/ }).click()
    const dialog = page.getByRole('dialog')
    await dialog.getByRole('button', { name: 'Cancel invite' }).waitFor()
    assert.ok(await dialog.getByRole('button', { name: 'Keep invite' }).isVisible())
  },
}
const home = {
  ...team,
  run: async (page: Page) => {
    await team.run(page)
    assert.equal(await page.getByRole('button', { name: /^Make (my )?default$/ }).count(), 1)
    await page.getByRole('button', { name: 'Make my default' }).scrollIntoViewIfNeeded()
  },
}
const spending = (status: number) => ({
  ...team,
  refused: 'status of ' + status,
  run: async (page: Page) => {
    let release!: () => void
    const gate = new Promise<void>((resolve) => { release = resolve })
    let first = true
    await page.route('**/v1/analytics/usage?*team=platform*', async (route) => {
      if (!first) return route.fulfill({ json: { totals: { calls: 42 }, groups: [] } })
      first = false
      await gate
      return route.fulfill({ status, json: { error: { message: 'Unavailable' } } })
    })
    await team.run(page)
    await page.getByText('Spent, last 30 days').scrollIntoViewIfNeeded()
    const loading = page.getByRole('status', { name: 'Loading spending' })
    await loading.waitFor()
    assert.equal(await page.getByText('Only its members and admins see this.').count(), 0)
    release()
    await loading.waitFor({ state: 'detached' })
    if (status === 403) {
      await page.getByText('Only its members and admins see this.').waitFor()
      assert.equal(await page.getByRole('button', { name: 'Try again' }).count(), 0)
      return
    }
    await page.getByRole('button', { name: 'Try again' }).click()
    await page.getByText(/^42 calls/).waitFor()
  },
})
const role = {
  ...invites.page,
  run: async (page: Page) => {
    await invites.page.run(page)
    const select = page.getByLabel('Invite as', { exact: true })
    await select.scrollIntoViewIfNeeded()
    if (page.viewportSize()!.width < 760) return
    const label = await page.getByText('Invite them as', { exact: true }).boundingBox()
    const box = await select.boundingBox()
    assert.ok(label && box && label.y >= box.y && label.y < box.y + box.height)
  },
}
const size: [number, number] = [390, 844]
export default {
  all, 'all-phone': { ...all, size },
  single, 'single-phone': { ...single, size },
  home, 'home-phone': { ...home, size },
  retry: spending(500), 'retry-phone': { ...spending(500), size },
  private: spending(403), 'private-phone': { ...spending(403), size },
  role, 'role-phone': { ...role, size }, 'role-tablet': { ...role, size: [760, 900] },
} satisfies Shots
