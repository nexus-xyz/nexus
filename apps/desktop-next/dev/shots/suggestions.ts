import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// A suggestion goes below the person's unsent words, even across a change of view.
const typed = 'Keep the examples short.'
const box = (page: Page) => page.locator('textarea[data-composer]:visible').first()
const suggest = async (page: Page, name: string, prompt: string) => {
  await box(page).fill(typed)
  await page.getByRole('button', { name }).click()
  assert.equal(await box(page).inputValue(), `${typed}\n\n${prompt}`)
}

export default {
  home: {
    world: 'empty',
    run: (page) => suggest(page, 'Make a one-page site for a project', 'Make a one-page site for '),
  },
  ask: {
    world: 'conversation',
    search: '&surface=panel',
    run: (page) => suggest(page, 'Explain a topic to me', 'Explain a topic to me'),
  },
  pull: {
    world: 'workbench',
    path: '/session/cs_bench',
    run: async (page) => {
      await box(page).fill(typed)
      await page.getByRole('button', { name: 'Pull request #12, open' }).click()
      await page.getByRole('button', { name: 'Checks, comments and merge' }).click()
      await page.getByRole('button', { name: 'Draft message to agent' }).click()
      assert.ok((await box(page).inputValue()).startsWith(`${typed}\n\nFix pull request #12`))
    },
  },
} satisfies Shots
