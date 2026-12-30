import assert from 'node:assert/strict'
import crew from './crew'
import type { Shots } from './shots'

export default {
  peek: {
    ...crew.agents,
    run: async (page) => {
      await page.getByRole('button', { name: /agents? running/ }).click()
      const tree = page.getByRole('tree', { name: 'Agents' })
      await tree.getByRole('treeitem', { name: /Schema for the limit/ }).press('Space')
      await page.getByRole('region', { name: 'Schema for the limit needs input' }).waitFor()
      const step = tree.getByText(/pnpm db:migrate/)
      await step.or(tree.getByText('Nothing yet.')).waitFor()
      assert.ok(await step.isVisible(), 'show the step that needs an answer')
      assert.doesNotMatch(await step.innerText(), /^Ran /)
      await tree.getByRole('treeitem', { name: /Schema for the limit/ }).press('Enter')
      await page
        .getByRole('region', { name: 'Schema for the limit', exact: true })
        .getByText(/pnpm db:migrate/)
        .waitFor()
    },
  },
} satisfies Shots
