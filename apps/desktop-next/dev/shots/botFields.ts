import type { Page } from 'playwright-core'
import bots from './bots'
import type { Shots } from './shots'

const edit = (phone = false) => ({
  ...bots.edit,
  size: (phone ? [390, 844] : [1280, 900]) as [number, number],
  run: async (page: Page) => {
    await bots.edit.run(page)
    const dialog = page.getByRole('dialog', { name: 'Edit Triage' })
    const projects = dialog.getByRole('button', { name: /^Projects/ })
    const value = await projects.innerText()
    const project = dialog.getByRole('button', { name: 'Projects: ' + value, exact: true })
    const fields = await dialog.getByRole('textbox').evaluateAll((inputs) => inputs.map((input) => getComputedStyle(input).fontWeight))
    if (!await project.count() || fields.some((weight) => weight !== '400')) throw new Error(`Projects: ${value}, matches: ${await project.count()}, field weights: ${fields}`)
    await project.scrollIntoViewIfNeeded()
  },
})

export default {
  edit: edit(),
  'edit-phone': edit(true),
} satisfies Shots
