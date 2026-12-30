import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'
import changes from './changes'

const pull = { world: 'workbench', path: '/session/cs_bench/pull/12' }
async function actions(page: Page) {
  await page.getByText('Ready to merge.').waitFor()
  const heading = page.getByRole('heading', { name: /^#12/ })
  const github = page.getByRole('button', { name: 'Open on GitHub' })
  const right = await github.evaluate((button) => button.getBoundingClientRect().right)
  assert.ok(right <= page.viewportSize()!.width, 'GitHub button must fit')
  assert.ok(await heading.evaluate((title) => title.clientWidth > 0), 'Show the pull request number')
  if (page.viewportSize()!.width === 390) await page.getByText('Keep where the person came from', { exact: true }).waitFor()
  assert.equal(await page.getByRole('button', { name: 'Draft message to agent' }).count(), 1)
}

export default {
  actions: { ...pull, run: actions },
  'actions-phone': { ...pull, size: [390, 844], run: actions },
  finished: {
    ...pull,
    run: async (page) => {
      await changes.merge.run(page)
      assert.equal(await page.getByRole('region', { name: 'Merge', exact: true }).getByRole('button').count(), 0)
    },
  },
} satisfies Shots
