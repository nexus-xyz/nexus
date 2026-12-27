import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { Page } from 'playwright-core'
import { hashOf } from './hash'

// The steps of `npm run core:check` for a session that branches out: it moves to a worktree of its own, and is forked.

interface Context {
  page: Page
  /** The folder of the project `bakery`. */
  project: string
  say(text: string): Promise<void>
  until(check: () => Promise<boolean> | boolean, what: string): Promise<void>
}

export function branchingSteps({ page, project, say, until }: Context): Record<string, () => Promise<unknown>> {
  const main = page.getByRole('main')
  const log = page.getByRole('log')
  const git = (folder: string, ...args: string[]) => execFileSync('git', args, { cwd: folder, encoding: 'utf8' })
  const folders = () => git(project, 'worktree', 'list', '--porcelain').split('\n').flatMap((line) => (line.startsWith('worktree ') ? [line.slice(9)] : []))
  const asked = 'hello from the project folder'
  const fromMenu = async (item: string) => {
    await page.getByRole('button', { name: new RegExp(`^${asked}`) }).first().click({ button: 'right' })
    // Moves are one menu further.
    if (item.startsWith('Move')) await page.getByRole('menuitem', { name: 'Move', exact: true }).click()
    await page.getByRole('menuitem', { name: item }).click()
  }

  /** The session that was moved, and its worktree. */
  let moved = { hash: '', tree: '' }
  const dialog = page.getByRole('dialog')
  const commit = (folder: string, message: string) => (git(folder, 'add', '-A'), git(folder, '-c', 'user.name=Test', '-c', 'user.email=test@example.com', 'commit', '-m', message))
  /** Asks to merge, in the Changes of the moved session as they are now. */
  const askToMerge = async () => {
    await page.evaluate((to) => void (location.hash = to), moved.hash)
    await log.waitFor()
    const pane = page.getByRole('complementary', { name: 'Session tools' })
    if (!(await pane.count())) await page.getByRole('button', { name: 'Show the side pane' }).click()
    // A commit from outside shows when Changes opens again, and longer than what was read counts as fresh.
    await pane.getByRole('tab', { name: /^Files/ }).first().click()
    await page.waitForTimeout(2500)
    await pane.getByRole('tab', { name: /^Changes/ }).first().click()
    // A project with a remote has it in the branch's menu.
    const inBar = pane.getByRole('button', { name: 'Merge into main…' })
    const inMenu = pane.getByRole('button', { name: new RegExp(`^${git(moved.tree, 'branch', '--show-current').trim()}`) })
    await inBar.or(inMenu).first().waitFor()
    await until(async () => {
      if (await inBar.count()) return true
      await inMenu.click()
      const item = page.getByRole('menuitem', { name: 'Merge into main…' })
      if (await item.count()) return (await item.click(), true)
      return (await page.keyboard.press('Escape'), false)
    }, 'nothing offers to merge into main')
    if (await inBar.count()) await inBar.click()
    await dialog.getByText(/^This merges .+ into main on this computer\./).waitFor()
  }

  return {
    'moves a session from the project’s folder to a new worktree, with what was not committed': async () => {
      await writeFile(join(project, 'crumb.txt'), 'Not committed.\n')
      await page.getByRole('button', { name: 'New session' }).first().click()
      const picker = main.getByRole('button', { name: /^(bakery|ferry|mill|No project)$/ }).first()
      if ((await picker.innerText()).trim() !== 'bakery') {
        await picker.click()
        await page.getByRole('menuitemcheckbox', { name: /^bakery/ }).or(page.getByRole('menuitem', { name: /^bakery/ })).first().click()
      }
      await main.getByRole('button', { name: /^(Local|Worktree)$/ }).click()
      await page.getByRole('menuitemcheckbox', { name: /^Project folder/ }).click()
      await say(asked)
      await log.getByText(asked, { exact: true }).waitFor()
      await log.getByText(/^Worked for/).waitFor({ timeout: 45_000 })
      const before = folders()
      await fromMenu('Move to a new worktree…')
      await page.getByRole('dialog').getByRole('button', { name: 'Move', exact: true }).click()
      await log.getByText(/^Moved to a new worktree/).waitFor({ timeout: 30_000 })
      const made = folders().filter((folder) => !before.includes(folder))
      assert.equal(made.length, 1, `new worktrees: ${made.join(', ')}`)
      assert.ok(existsSync(join(made[0]!, 'crumb.txt')), 'the uncommitted file did not come along')
      await until(() => git(project, 'status', '--porcelain') === '', `the project’s folder is not clean: ${git(project, 'status', '--porcelain')}`)
      moved = { hash: await hashOf(page), tree: made[0]! }
    },
    'forks a session: the history and the files up to that turn are in a worktree of its own': async () => {
      const before = folders()
      await fromMenu('Fork…')
      await page.getByRole('dialog').getByRole('button', { name: /The latest turn/ }).click()
      await log.getByText(/^Forked from ".*" after 1 turn\./).waitFor({ timeout: 30_000 })
      await log.getByText(asked, { exact: true }).waitFor()
      const made = folders().filter((folder) => !before.includes(folder))
      assert.equal(made.length, 1, `new worktrees: ${made.join(', ')}`)
      assert.ok(existsSync(join(made[0]!, 'crumb.txt')), 'the fork does not have the files of that turn')
    },
    'merges back: not while a file is not committed, then into main, and the branch and the folder stay': async () => {
      const before = git(project, 'rev-parse', 'main')
      await askToMerge()
      await dialog.getByText('1 file is not committed yet. Commit first.').waitFor()
      assert.ok(await dialog.getByRole('button', { name: 'Merge', exact: true }).isDisabled(), 'Merge can be pressed')
      await dialog.getByRole('button', { name: 'Cancel' }).click()
      assert.equal(git(project, 'rev-parse', 'main'), before)
      commit(moved.tree, 'A crumb')
      const branch = git(moved.tree, 'branch', '--show-current')
      await askToMerge()
      await dialog.getByRole('button', { name: 'Merge', exact: true }).click()
      await page.getByText('Merged into main', { exact: true }).waitFor()
      assert.match(git(project, 'log', '--format=%s', 'main'), /^A crumb$/m)
      assert.ok(existsSync(join(project, 'crumb.txt')), 'the project’s folder does not have the file')
      assert.equal(git(moved.tree, 'branch', '--show-current'), branch)
    },
    'merges back: a conflict names its file, and both branches are as they were': async () => {
      await writeFile(join(project, 'crumb.txt'), 'From the project.\n')
      commit(project, 'Their crumb')
      await writeFile(join(moved.tree, 'crumb.txt'), 'From the session.\n')
      commit(moved.tree, 'Our crumb')
      const now = () => [project, moved.tree].map((folder) => git(folder, 'rev-parse', 'HEAD') + git(folder, 'status', '--porcelain'))
      const before = now()
      await askToMerge()
      await dialog.getByRole('button', { name: 'Merge', exact: true }).click()
      await dialog.getByText("Couldn't merge into main").waitFor()
      await dialog.getByRole('list', { name: 'Files with conflicts' }).getByText('crumb.txt', { exact: true }).waitFor()
      assert.deepEqual(now(), before)
      await dialog.getByRole('button', { name: 'Close' }).last().click()
    },
  }
}
