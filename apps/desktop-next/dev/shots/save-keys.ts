import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import bots from './bots'
import settings from './settings'
import type { Shots } from './shots'

const trigger = {
  ...bots.github,
  run: async (page: Page) => {
    await bots.github.run(page)
    const instructions = page.getByLabel('Trigger instructions')
    await instructions.fill('Check the build.')
    await instructions.press('Enter')
    assert.equal(await instructions.inputValue(), 'Check the build.\n')
    const branch = page.getByPlaceholder('Any branch')
    await branch.fill('release')
    await branch.press('Enter')
    await branch.waitFor({ state: 'detached' })
    await page.getByText(/release/).first().waitFor()
  },
}

const team = {
  ...settings.team,
  run: async (page: Page) => {
    await settings.team.run(page)
    const name = page.getByRole('textbox', { name: 'Name', exact: true })
    await name.fill('Infrastructure')
    const saved = page.getByRole('button', { name: 'Save changes' })
    assert.ok(await saved.isEnabled())
    await name.press('Enter')
    await saved.and(page.locator(':disabled')).waitFor()
    await page.getByText('Infrastructure', { exact: true }).first().waitFor()
  },
}

const size: [number, number] = [390, 844]
export default {
  trigger,
  'trigger-phone': { ...trigger, size },
  team,
  'team-phone': { ...team, size },
} satisfies Shots
