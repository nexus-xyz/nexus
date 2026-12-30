import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import { open } from './picker'
import type { Shots } from './shots'

const draft = (key: boolean) => ({
  path: '/session/cs_login',
  run: async (page: Page) => {
    await page.getByText('All 48 tests pass.').waitFor()
    const box = page.locator('main textarea:not([inert] *)')
    await box.fill('First draft')
    await box.press('ControlOrMeta+s')
    await page.getByRole('button', { name: 'Saved drafts (1)' }).click()
    const list = page.getByRole('list', { name: 'Saved drafts' })
    if (key) await list.getByRole('button', { name: 'First draft' }).press('Delete')
    else await list.getByRole('button', { name: 'Delete draft' }).click()
    await list.waitFor({ state: 'detached' })
    await box.fill('Second draft')
    await box.press('ControlOrMeta+s')
    await page.getByRole('button', { name: 'Saved drafts (1)' }).waitFor()
    assert.equal(await list.count(), 0, 'Stashing reopened the deleted draft list')
  },
})

const pin = {
  world: 'accounts-four',
  run: async (page: Page) => {
    await page.evaluate(() => {
      sessionStorage.setItem('keeps', 'yes')
      localStorage.setItem('nexus.pinned-models', JSON.stringify(Array.from({ length: 9 }, (_, i) => ({ id: 'agent/' + i, name: 'Model ' + i }))))
    })
    await page.reload()
    await open(page)
    const search = page.getByRole('combobox', { name: 'Search models' })
    await search.fill('sonnet acme')
    await page.getByRole('option', { name: /Sonnet/ }).first().waitFor()
    await page.getByRole('button', { name: /You can pin up to/ }).first().waitFor()
    await search.press('ControlOrMeta+Enter')
    await page.getByText('You can pin up to 9 models. Unpin one to add another.', { exact: true }).first().waitFor()
  },
}

const size: [number, number] = [390, 844]
export default {
  draft: draft(true),
  'draft-phone': { ...draft(false), size },
  pin,
  'pin-phone': { ...pin, size },
} satisfies Shots
