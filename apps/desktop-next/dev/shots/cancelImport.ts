import type { Page } from 'playwright-core'
import nexus from './nexus'
import type { Shots } from './shots'

const review = (cancel = false) => ({
  ...nexus['memory-import'],
  run: async (page: Page) => {
    let imported = false
    page.on('request', (request) => {
      if (request.url().endsWith('/agent/memory/import')) imported = true
    })
    await nexus['memory-import'].run(page)
    await page.getByRole('textbox', { name: 'Answer' }).fill('- Prefer the window seat.\n- Take the morning train.')
    await page.getByRole('button', { name: 'Review notes' }).click()
    const dialog = page.getByRole('dialog', { name: 'Choose what to import' })
    await dialog.getByRole('checkbox', { name: /Import “Prefer/ }).click()
    await page.keyboard.press('Escape')
    const leave = dialog.getByRole('button', { name: 'Cancel', exact: true })
    if (!await leave.count()) throw new Error('No direct way to cancel after selecting a note')
    if (!cancel) return
    await leave.click()
    await dialog.waitFor({ state: 'detached' })
    if (imported) throw new Error('Cancel imported notes')
    await nexus['memory-import'].run(page)
    if (await page.getByRole('textbox', { name: 'Answer' }).inputValue()) throw new Error('Cancel kept the draft')
  },
})

export default {
  selected: review(),
  'selected-phone': { ...review(), size: [390, 844] },
  cancel: review(true),
  'cancel-phone': { ...review(true), size: [390, 844] },
} satisfies Shots
