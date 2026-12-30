import type { Page } from 'playwright-core'
import pdf from './pdf'
import type { Shots } from './shots'

async function phone(page: Page) {
  await page.setViewportSize({ width: 390, height: 844 })
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Files', exact: true }).click()
}

const unpinned = (narrow = false) => ({
  ...pdf.notesAgain,
  run: async (page: Page) => {
    await pdf.notesAgain.run(page)
    if (narrow) {
      await page.keyboard.press('Escape')
      await phone(page)
      await page.getByRole('button', { name: /^Unpinned notes/ }).click()
    }
    const note = page.getByRole('note', { name: 'Note of page 2' })
    const edit = note.getByRole('button', { name: /Compare with/ })
    if (!(await edit.count())) throw new Error('The note text cannot take keyboard focus')
    await edit.press('Enter')
    const field = note.getByRole('textbox', { name: 'Note' })
    await field.and(page.locator(':focus')).waitFor()
    await page.keyboard.type(' Check the source.')
    if (!(await field.inputValue()).endsWith('Check the source.')) throw new Error('The editor did not get the keys')
  },
})

const filtered = (narrow = false) => ({
  ...pdf.notes,
  run: async (page: Page) => {
    await pdf.notes.run(page)
    if (narrow) {
      await phone(page)
      await page.getByRole('tab', { name: 'Notes' }).click()
    }
    const search = page.getByLabel('Search notes')
    await search.press('ArrowDown')
    await page.keyboard.press('ArrowDown')
    await page.keyboard.press('ArrowDown')
    await search.fill('Compare')
    await search.press('ArrowDown')
    const list = page.getByRole('listbox', { name: 'Notes' })
    const only = list.getByRole('option')
    if ((await list.getAttribute('aria-activedescendant')) !== (await only.getAttribute('id'))) throw new Error('No active note after filtering')
    await page.keyboard.press('Enter')
    if (narrow) await list.waitFor({ state: 'hidden' })
    else await only.and(page.locator('[aria-selected=true]')).waitFor()
  },
})

export default {
  unpinned: unpinned(),
  'unpinned-phone': unpinned(true),
  filtered: filtered(),
  'filtered-phone': filtered(true),
} satisfies Shots
