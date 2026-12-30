import type { Page } from 'playwright-core'
import apps from './apps'
import type { Shots } from './shots'

const refused = {
  ...apps.member,
  run: async (page: Page) => {
    await apps.member.run(page)
    const amount = page.getByRole('textbox', { name: 'Monthly cap in dollars' })
    await amount.scrollIntoViewIfNeeded()
    const id = await amount.getAttribute('aria-describedby')
    if (!id || !await page.locator(`[id="${id}"]`).getByText(/Ask an owner or admin/).count()) throw new Error('The cap needs its own message')
    if (await amount.getAttribute('aria-invalid') !== 'true') throw new Error('The rejected value should be marked')
    await amount.fill('35')
    if (await amount.getAttribute('aria-invalid') === 'true') throw new Error('Check the new value on its own')
    await amount.fill('50')
  },
}
const deploy = {
  ...apps.deploy,
  run: async (page: Page) => {
    await page.getByText('Monthly cap', { exact: true }).waitFor()
    if (!await page.getByRole('button', { name: 'Deploy a new version with an agent' }).count()) throw new Error('Name the agent action')
  },
}

export default {
  refused,
  'refused-phone': { ...refused, size: [390, 844] },
  deploy,
  'deploy-phone': { ...deploy, size: [390, 844] },
} satisfies Shots
