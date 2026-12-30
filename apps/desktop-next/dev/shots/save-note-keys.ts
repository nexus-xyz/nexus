import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import notes from './shared-notes'
import type { Shots } from './shots'

const text = 'Build with pnpm.'
const field = (page: Page) => page.getByRole('dialog').getByRole('textbox', { name: 'Note' })
const open = async (page: Page) => {
  await notes.empty.run(page)
  await page.getByRole('button', { name: 'Add note', exact: true }).click()
  await field(page).fill(text)
}
const add = {
  ...notes.empty,
  run: async (page: Page) => {
    await open(page)
    await field(page).press('Enter')
    assert.equal(await field(page).inputValue(), text + '\n')
    await field(page).press('ControlOrMeta+Enter')
    await page.getByRole('main').getByText(text, { exact: true }).waitFor()
  },
}
const existing = (edit: boolean) => ({
  ...notes.empty,
  run: async (page: Page) => {
    await open(page)
    const dialog = page.getByRole('dialog')
    await dialog.getByRole('button', { name: 'Add note' }).click()
    await page.getByRole('button', { name: /Options for “Build with pnpm/ }).click()
    await page.getByRole('menuitem', { name: edit ? 'Edit' : 'Move' }).click()
    if (edit) {
      await field(page).fill('Build with npm.')
      await field(page).press('ControlOrMeta+Enter')
      await page.getByRole('main').getByText('Build with npm.', { exact: true }).waitFor()
    } else {
      assert.equal(await dialog.getByRole('combobox').innerText(), 'Choose a place')
      assert.ok(await dialog.getByRole('button', { name: 'Move' }).isDisabled())
    }
  },
})

const size: [number, number] = [390, 844]
export default {
  add,
  'add-phone': { ...add, size },
  edit: existing(true),
  'edit-phone': { ...existing(true), size },
  move: existing(false),
  'move-phone': { ...existing(false), size },
} satisfies Shots
