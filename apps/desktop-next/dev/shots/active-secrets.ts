import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const path = '/session/cs_login'
const search = '&secrets'
const open = async (page: Parameters<NonNullable<Shots[string]['run']>>[0]) => {
  await page.getByRole('button', { name: 'Active secrets' }).click()
  await page.getByText('DATABASE_URL').waitFor()
}

const retry = (keys: boolean) => ({
  path,
  search: `${search}=fail`,
  run: async (page: Page) => {
    await open(page)
    const revoke = page.getByRole('button', { name: 'Revoke DATABASE_URL' })
    await revoke.hover()
    const before = await revoke.boundingBox()
    assert.ok(before)
    if (keys) await revoke.press('Enter')
    else await revoke.click()
    await page.getByRole('alert').filter({ hasText: "Couldn't revoke." }).waitFor()
    const after = await revoke.boundingBox()
    assert.ok(after && Math.abs(after.y - before.y) < 2, 'Keep Revoke in the same position')
  },
})

export default {
  // Only the key in the bar, while a secret is active.
  bar: { path, search, run: (page) => page.getByRole('button', { name: 'Active secrets' }).waitFor() },
  menu: { path, search, run: open },
  failed: retry(false),
  'failed-keys': retry(true),
  narrow: { path, search, size: [1050, 640], run: open },
} satisfies Shots
