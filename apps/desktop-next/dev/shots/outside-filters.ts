import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const change = (keys: boolean, finish = false) => ({
  world: 'external-shares',
  path: '/settings?section=external-shares',
  run: async (page: Page) => {
    const title = 'Launch numbers for investors'
    const check = page.getByRole('checkbox', { name: 'Select ' + title })
    if (keys) await check.press('Space')
    else await check.click()
    const stop = page.getByRole('button', { name: 'Stop sharing 1' })
    await stop.waitFor()
    const totals = page.getByText(/links: .* for specific people/)
    const before = await totals.innerText()
    const request = '**/v1/artifacts/external?*'
    let release!: () => void
    const held = new Promise<void>((resolve) => (release = resolve))
    await page.route(request, async (route) => {
      await held
      await route.continue()
    })
    const loading = page.waitForRequest(request)
    if (keys) {
      const search = page.getByLabel('Search titles')
      await search.fill('Press kit')
    } else {
      await page.getByRole('combobox', { name: 'Access', exact: true }).click()
      await page.getByRole('option', { name: 'Specific people' }).click()
    }
    await loading
    await page.getByRole('combobox', { name: 'Access', exact: true }).waitFor()
    const row = page.getByRole('button', { name: title })
    assert.ok(await row.isVisible(), 'Keep the previous rows while the filter loads')
    assert.ok((await totals.innerText()).includes(before))
    await page.getByText('Updating…', { exact: true }).waitFor()
    for (const control of [check, stop, row, page.getByRole('button', { name: /^Select all/ })]) {
      assert.ok(await control.isDisabled(), 'Only act on the new results')
    }
    if (!finish) return
    release()
    await row.waitFor({ state: 'detached' })
    await page.getByText('Updating…', { exact: true }).waitFor({ state: 'hidden' })
    assert.equal(await stop.count(), 0)
    const press = page.getByRole('button', { name: 'Press kit', exact: true })
    if (keys) await press.press('Enter')
    else await press.click()
    await page.getByRole('dialog', { name: 'Press kit' }).waitFor()
  },
})

export default {
  updating: change(false),
  filtered: change(false, true),
  searched: change(true, true),
} satisfies Shots
