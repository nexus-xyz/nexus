import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { Locator, Page } from 'playwright-core'

// The steps of `npm run core:check` for committing from Changes: what goes in is what was said, and it stays true.

interface Context {
  page: Page
  pane: Locator
  /** The environment's home, for git's identity. */
  home: string
  /** The folder the session works in: its worktree. */
  tree(): string
  say(text: string): Promise<void>
  tool(name: string): Promise<void>
  until(check: () => Promise<boolean> | boolean, what: string): Promise<void>
}

export function changesSteps({ page, pane, home, tree, say, tool, until }: Context): Record<string, () => Promise<unknown>> {
  const git = (...args: string[]) => execFileSync('git', args, { cwd: tree(), encoding: 'utf8', env: { ...process.env, HOME: home } })
  const log = () => git('log', '-1', '--format=%s').trim()
  const uncommitted = () => git('status', '--porcelain').split('\n').filter(Boolean).length
  const commit = pane.getByRole('button', { name: 'Commit', exact: true })
  const foot = pane.locator('[data-bottom-bar]')
  const message = pane.getByRole('textbox', { name: 'Commit message' })
  const dialog = page.getByRole('dialog')

  return {
    'shows at once what was changed outside, in the list and at the foot alike': async () => {
      await tool('Changes')
      await foot.getByText('Nothing to commit').waitFor()
      await writeFile(join(tree(), 'mine-1.txt'), 'One.\n')
      await writeFile(join(tree(), 'mine-2.txt'), 'Two.\n')
      // Nobody presses Refresh: the engine looks every few seconds.
      await foot.getByText('2 files to commit').waitFor({ timeout: 20_000 })
      await message.fill('Should not happen')
      assert.ok(await commit.isEnabled())
    },
    'says before a commit which files the session did not change, and a double click does not take them': async () => {
      const worked = page.getByText(/^Worked for/)
      const turns = await worked.count()
      await say('write once more')
      await until(async () => (await worked.count()) > turns, 'the turn did not end')
      // What the session changed is read at the end of its turn, which the engine saves a moment later.
      await page.waitForTimeout(3000)
      await writeFile(join(tree(), 'after.txt'), 'Written after the turn.\n')
      await tool('Changes')
      const files = () => uncommitted()
      await foot.getByText(`${files()} files to commit`).waitFor({ timeout: 20_000 })
      // What the session did not change is one press away, not only named.
      await foot.getByRole('button', { name: 'Show' }).click()
      await pane.getByText('Written after the turn.').waitFor()
      const before = log()
      const many = files()
      await message.fill('Everything listed')
      await commit.dblclick()
      await dialog.getByText(/that this session didn't change/).waitFor()
      await dialog.getByText('after.txt').waitFor()
      await page.screenshot({ path: 'out/smoke/commit-ask.png' })
      await page.waitForTimeout(1500)
      assert.equal(log(), before, 'the double click committed')
      await dialog.getByRole('button', { name: 'Cancel' }).click()
      await commit.click()
      await dialog.getByRole('button', { name: new RegExp(`^Commit ${many} files`) }).waitFor()
      await page.waitForTimeout(800)
      await dialog.getByRole('button', { name: new RegExp(`^Commit ${many} files`) }).click()
      await until(() => log() === 'Everything listed', `the last commit is "${log()}"`)
      assert.equal(git('show', '--name-only', '--format=').split('\n').filter(Boolean).length, many, 'the commit does not hold the number that was said')
      await foot.getByText('Nothing to commit').waitFor()
    },
  }
}
