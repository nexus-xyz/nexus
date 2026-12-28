import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const setup = {
  path: '/settings?section=agents',
  run: async (page: Page) => {
    await page.getByRole('button', { name: 'Codex', exact: true }).click()
    await page.getByRole('button', { name: 'Show steps' }).click()
    await page.getByText('nexus spend').scrollIntoViewIfNeeded()
  },
}

export default { wide: setup, phone: { ...setup, size: [390, 844] } } satisfies Shots
