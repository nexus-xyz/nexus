import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const SCRATCH = 'scratchpad/wt-pr2'

/** The log's words, with no step's path said from the scratch folder. */
async function saysNoScratch(page: Page) {
  const words = await page.getByRole('log').innerText()
  assert.ok(!words.includes(SCRATCH), `a step names the scratch folder:\n${words}`)
  return words
}

export default {
  // A sub-agent's steps say their paths from the folder it works in: the edited file is agents/claude/profile.ts,
  // its name brighter than its folder, and its first command has no cd before it.
  paths: {
    world: 'subagent',
    path: '/session/cs_sub',
    run: async (page) => {
      const log = page.getByRole('log')
      await log.getByRole('article', { name: /^Sub-agent: / }).getByRole('button').first().click()
      await log.getByText('profile.ts', { exact: true }).first().waitFor()
      await log.getByRole('button', { name: /Explored a file, ran a command/ }).click()
      await log.getByText('git status --short', { exact: true }).waitFor()
      const words = await saysNoScratch(page)
      assert.match(words, /agents\/claude\/profile\.ts/)
    },
  },
} satisfies Shots
