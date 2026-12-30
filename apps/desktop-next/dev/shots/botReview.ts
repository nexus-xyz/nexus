import type { Page } from 'playwright-core'
import bots from './bots'
import type { Shots } from './shots'

const edit = (kind: 'trust' | 'clash' | 'name') => ({
  ...bots.edit,
  run: async (page: Page) => {
    if (kind === 'clash') await bots['edit-clash'].run(page)
    else {
      await bots.edit.run(page)
      const dialog = page.getByRole('dialog')
      if (kind === 'name') await dialog.getByLabel('Name', { exact: true }).fill('')
      else {
        await dialog.getByRole('combobox', { name: 'Trust' }).click()
        await page.getByRole('option', { name: 'Trusted' }).click()
        await dialog.getByLabel('Instructions').scrollIntoViewIfNeeded()
      }
      await dialog.getByRole('button', { name: 'Save' }).click()
    }
    const message = page.getByRole('dialog').getByRole('alert')
    await message.waitFor()
    if (!await message.evaluate((el) => {
      const frame = el.closest('.scroll-y')!.getBoundingClientRect()
      const box = el.getBoundingClientRect()
      return box.top >= frame.top - 1 && box.bottom <= frame.bottom + 1
    })) throw new Error('The message must be visible above the buttons')
  },
})

const proposal = {
  ...bots['setup-preview'],
  run: async (page: Page) => {
    await page.route('**/v1/bots/bot_docs/setup', async (route) => {
      const response = await route.fetch()
      const setup = await response.json()
      setup.proposals[0].change.instructions = 'Check that every link in the article opens the right page.\n'.repeat(16) + 'Then summarize the results.'
      await route.fulfill({ response, json: setup })
    })
    await page.reload()
    const instructions = page.getByLabel('Instructions', { exact: true }).filter({ hasText: 'Then summarize' })
    await instructions.waitFor()
    await instructions.evaluate((el) => el.scrollIntoView({ block: 'end' }))
    if (await instructions.evaluate((el) => el.clientHeight < el.scrollHeight)) throw new Error('The proposal needs a second scrollbar')
  },
}
export default {
  question: { ...edit('trust'), size: [1280, 610] },
  'question-phone': { ...edit('trust'), size: [390, 610] },
  clash: { ...edit('clash'), size: [1280, 610] },
  'clash-phone': { ...edit('clash'), size: [390, 610] },
  name: { ...edit('name'), size: [1280, 610] },
  'name-phone': { ...edit('name'), size: [390, 610] },
  proposal,
  'proposal-phone': { ...proposal, size: [390, 844] },
} satisfies Shots
