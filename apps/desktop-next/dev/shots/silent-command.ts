import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const at = { world: 'silent-command', path: '/session/cs_silent' }
const step = (page: Page) => page.getByRole('button', { name: /No output for 15 min.*gw-fixaudit/ })

export default {
  // Both rows start folded: the one the engine named, and the one read from its words.
  folded: {
    ...at,
    run: async (page) => {
      await step(page).waitFor()
      assert.equal(await step(page).getAttribute('aria-expanded'), 'false')
      await page.getByRole('button', { name: /No output for 15 min.*cargo test -p auth/ }).waitFor()
      await page.getByText("The agent wasn't told: notice limit reached").waitFor()
      await page.getByText('Stopped', { exact: true }).waitFor()
      assert.equal(await page.getByText(/The watched command/).count(), 0, 'no line between hairlines')
    },
  },
  // Under the pointer, a running command offers Output and Stop.
  hover: {
    ...at,
    run: async (page) => {
      await step(page).hover()
      await page.getByRole('button', { name: 'Stop', exact: true }).waitFor({ state: 'visible' })
    },
  },
  // Opened, it shows the output and what the agent was told; pressed again, it folds.
  open: {
    ...at,
    run: async (page) => {
      await step(page).click()
      await page.getByText('Told the agent:').waitFor()
      assert.equal(await step(page).getAttribute('aria-expanded'), 'true')
      await step(page).press('Enter')
      await page.getByText('Told the agent:').waitFor({ state: 'detached' })
      await step(page).click()
      await page.getByText('Told the agent:').waitFor()
    },
  },
} satisfies Shots
