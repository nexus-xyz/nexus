import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const answers = {
  world: 'channels',
  path: '/channel/general',
  run: async (page: Page) => {
    await page.getByRole('button', { name: 'Ask Nexus privately' }).click()
    const field = page.getByRole('textbox', { name: 'Ask Nexus privately' })
    await field.fill('Summarize the discussion.\n' + 'What else changed?\n'.repeat(36))
    await field.press('Enter')
    const log = page.getByRole('log', { name: 'Private answers' })
    await log.getByRole('button', { name: 'Add to message box' }).waitFor()
    assert.ok(await log.evaluate((el) => el.scrollHeight > el.clientHeight && el.scrollHeight - el.scrollTop - el.clientHeight < 2), 'The answer is below the visible log')
  },
}

export default {
  answers,
  'answers-phone': { ...answers, size: [390, 844] },
} satisfies Shots
