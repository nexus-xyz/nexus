import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const files = {
  path: '/?project=pr_app',
  run: async (page: Page) => {
    await page.getByRole('button', { name: /^(Local|Worktree)$/ }).click()
    await page.getByRole('menuitem', { name: /Review a pull request/ }).click()
    const link = page.getByRole('textbox', { name: 'Pull request link' })
    const review = page.getByRole('button', { name: 'Review', exact: true })
    await link.fill('https://github.com/acme/website/issues/12')
    assert.ok(await review.isDisabled())
    await link.fill('https://github.com/acme/website/pull/12/files#diff-1')
    assert.ok(await review.isEnabled())
    await link.press('Enter')
    await page.getByRole('button', { name: 'Review #12' }).waitFor()
  },
}

export default {
  files,
  'files-phone': { ...files, size: [390, 844] },
} satisfies Shots
