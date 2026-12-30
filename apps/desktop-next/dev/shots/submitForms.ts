import type { Page } from 'playwright-core'
import retry from './agent-retry'
import schedules from './schedules'
import type { Shots } from './shots'

async function names(page: Page) {
  await retry.choices.run(page)
  const form = page.getByRole('dialog')
  const agent = await form.getByRole('combobox', { name: 'Agent' }).innerText()
  const model = await form.getByRole('combobox', { name: 'Model' }).innerText()
  if (!agent.includes('Claude Code') || !model.includes('Opus 5.6')) throw new Error(`Missing agent or model name: ${agent}, ${model}`)
}

async function enter(page: Page) {
  await schedules.form.run(page)
  const form = page.getByRole('dialog')
  const name = form.getByRole('textbox', { name: 'Name' })
  await name.fill('Review at dawn')
  await name.press('Enter')
  await form.waitFor({ state: 'hidden' })
  await page.getByRole('main').getByText('Review at dawn', { exact: true }).first().waitFor()
}

export default {
  names: { ...retry.choices, run: names },
  'names-phone': { ...retry['choices-phone'], run: names },
  enter: { ...schedules.form, run: enter },
  'enter-phone': { ...schedules['form-phone'], run: enter },
} satisfies Shots
