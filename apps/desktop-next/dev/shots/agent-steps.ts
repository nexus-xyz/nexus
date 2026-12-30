import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

async function run(page: Page) {
  const setup = page.getByRole('region', { name: 'Set up any terminal' })
  const show = setup.getByRole('button', { name: 'Show steps' })
  await show.first().click()
  await setup.getByText('Install Claude Code', { exact: true }).waitFor()
  await setup.evaluate((el) => el.scrollIntoView({ block: 'start' }))
  assert.match(await setup.innerText(), /Claude Code[\s\S]*Install Claude Code[\s\S]*Codex/)
}

export default {
  steps: { path: '/settings?section=agents', run },
  'steps-phone': { path: '/settings?section=agents', size: [390, 844], run },
} satisfies Shots
