import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import outside from './outside'
import type { Shots } from './shots'

const link = (status: number, retry = false) => ({
  ...outside.list,
  refused: 'status of ' + status,
  run: async (page: Page) => {
    await outside.list.run(page)
    const url = '**/v1/artifacts/art_10'
    await page.route(url, (route) => route.fulfill({ status, json: { error: { message: 'Unavailable' } } }), { times: 1 })
    const read = page.waitForResponse((answer) => answer.url().endsWith('/v1/artifacts/art_10') && answer.status() === status)
    await page.getByRole('button', { name: 'Launch numbers for investors', exact: true }).click()
    await read
    const dialog = page.getByRole('dialog')
    if (status !== 500) {
      await dialog.getByText('This link is unavailable.').waitFor()
      assert.equal(await dialog.getByRole('button', { name: 'Try again' }).count(), 0)
      return
    }
    await dialog.getByRole('alert').filter({ hasText: "Couldn't load this link." }).waitFor()
    const copy = dialog.getByRole('button', { name: 'Copy link' })
    assert.ok(await copy.isDisabled())
    if (retry) {
      await dialog.getByRole('button', { name: 'Try again' }).click()
      await dialog.getByRole('button', { name: 'Copy link', disabled: false }).waitFor()
      assert.equal(await dialog.getByRole('alert').count(), 0)
    }
  },
})
const size: [number, number] = [390, 844]
export default {
  failed: link(500), 'failed-phone': { ...link(500), size },
  missing: link(404), 'missing-phone': { ...link(404), size },
  unavailable: link(403), retry: link(500, true),
} satisfies Shots
