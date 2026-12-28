import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const ready = async (page: Page) => {
  await page.getByRole('group', { name: 'Agents working' }).getByText('1 Claude Code · 1 Codex').waitFor()
  await page.getByRole('group', { name: 'Organization budget left' }).waitFor()
}

export default {
  wide: { path: '/settings?section=overview', size: [1280, 800], run: ready },
  middle: { path: '/settings?section=overview', size: [860, 900], run: ready },
  phone: { path: '/settings?section=overview', size: [390, 844], run: ready },
} satisfies Shots
