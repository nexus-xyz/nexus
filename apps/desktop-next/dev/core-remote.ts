import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { Locator, Page } from 'playwright-core'

// The steps of `npm run core:check` for a repository that has a remote: push, open a pull request, answer its review,
// merge it, and a page of a server in the Browser. The remote is a bare repository in the private home, and `gh` is
// dev/core-gh.mjs.

interface Context {
  page: Page
  pane: Locator
  home: string
  project: string
  /** The session in the project, and its worktree. */
  bench(): { hash: string; tree: string }
  tool(name: string): Promise<void>
  until(check: () => Promise<boolean> | boolean, what: string): Promise<void>
}

export function remoteSteps({ page, pane, home, project, bench, tool, until }: Context): Record<string, () => Promise<unknown>> {
  const bare = join(home, 'bakery.git')
  const git = (cwd: string, ...args: string[]) => execFileSync('git', args, { cwd, encoding: 'utf8', env: { ...process.env, HOME: home }, stdio: ['ignore', 'pipe', 'ignore'] }).trim()
  const branch = () => git(bench().tree, 'branch', '--show-current')
  return {
    'pushes the session’s branch to the remote': async () => {
      // The hidden shell is a login shell: it finds this `gh` first.
      for (const file of ['.profile', '.bash_profile', '.zprofile']) await writeFile(join(home, file), 'export PATH="$HOME/bin:$PATH"\n')
      await writeFile(join(home, 'bin', 'gh'), `#!/bin/sh\nexec '${process.execPath}' '${join(import.meta.dirname, 'core-gh.mjs')}' "$@"\n`, { mode: 0o755 })
      git(home, 'init', '--bare', '-b', 'main', bare)
      git(project, 'remote', 'add', 'origin', bare)
      git(project, 'push', '-u', 'origin', 'main')
      git(project, 'remote', 'set-head', 'origin', 'main')
      await page.reload()
      await page.locator('html[data-ready]').waitFor()
      await page.evaluate('globalThis.__name = (value) => value')
      await page.evaluate((to) => void (location.hash = to), bench().hash)
      await tool('Changes')
      await pane.getByRole('button', { name: 'Push', exact: true }).click()
      await until(() => git(bare, 'branch', '--list', branch()) !== '', `the remote has no ${branch()}`)
      assert.equal(git(bare, 'log', '-1', '--format=%s', branch()), git(bench().tree, 'log', '-1', '--format=%s'))
    },
    'says git’s own words when the remote moved, and pushes after a rebase': async () => {
      const commit = async (cwd: string, name: string) => {
        await writeFile(join(cwd, name), `${name}\n`)
        git(cwd, 'add', name)
        git(cwd, '-c', 'user.name=Test', '-c', 'user.email=test@example.com', 'commit', '-m', name)
      }
      const other = join(home, 'other')
      // Asked once: in the middle of a rebase there is none.
      const its = branch()
      git(home, 'clone', '-b', its, bare, other)
      await commit(other, 'theirs.txt')
      git(other, 'push')
      // A rebase needs a clean tree: what the earlier steps left goes in too.
      git(bench().tree, 'add', '-A')
      await commit(bench().tree, 'mine.txt')
      // A commit from outside shows when Changes opens again.
      await tool('Files')
      // Longer than what was read counts as fresh.
      await page.waitForTimeout(2500)
      await tool('Changes')
      await pane.getByRole('button', { name: 'Push', exact: true }).click()
      await page.getByText('The Git command failed', { exact: true }).waitFor()
      await page.getByText(/rejected|fetch first|non-fast-forward/).first().waitFor()
      await pane.getByRole('button', { name: /^(Rebase|Pull)$/ }).click()
      await until(() => existsSync(join(bench().tree, 'theirs.txt')), 'the other commit did not come')
      await pane.getByRole('button', { name: 'Push', exact: true }).click()
      await until(() => git(bare, 'log', '-1', '--format=%s', its) === 'mine.txt', 'the push did not arrive')
    },
    'opens a pull request, answers its review and merges it': async () => {
      await page.getByRole('button', { name: 'Open PR' }).click()
      const form = page.getByRole('dialog')
      await form.getByRole('textbox', { name: 'Title' }).fill('Bread daily')
      await form.getByRole('button', { name: 'Open pull request' }).click()
      await page.getByRole('heading', { name: /#1 .*Bread daily/ }).waitFor()
      const comments = page.getByRole('region', { name: /Review comments/ })
      await comments.getByRole('textbox', { name: 'Reply on README.md:1' }).fill("Every day, it's in $HOURS")
      await comments.getByRole('button', { name: 'Reply', exact: true }).click()
      await comments.getByText("Every day, it's in $HOURS").waitFor()
      await comments.getByRole('button', { name: 'Resolve', exact: true }).click()
      await page.getByRole('region', { name: 'Review comments: 0 open of 1' }).waitFor()
      await page.getByRole('button', { name: 'Squash and merge…' }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Squash and merge' }).click()
      await page.getByText('Merged', { exact: true }).first().waitFor()
      assert.equal(JSON.parse(await readFile(join(home, 'gh.json'), 'utf8')).state, 'MERGED')
      // Each `gh` was typed into a hidden shell, which the agent cannot read.
      await tool('Commands')
      await pane.getByRole('tab', { name: /History/ }).click()
      assert.equal(await pane.getByRole('button', { name: /gh (pr|api)/ }).count(), 0, 'a command of the app is listed as one of the agent’s')
    },
    'shows in the Browser a server that was started in the session’s terminal': async () => {
      await page.evaluate((to) => void (location.hash = to), bench().hash)
      const panel = page.getByRole('region', { name: 'Terminal', exact: true })
      if (!(await panel.count())) await page.getByRole('button', { name: 'Show the terminal' }).click()
      await panel.locator('.xterm').click()
      await page.keyboard.type('python3 -m http.server 0 --bind 127.0.0.1')
      await page.keyboard.press('Enter')
      let port = ''
      await until(async () => !!(port = /port (\d+)/.exec(await panel.locator('.xterm-rows').innerText())?.[1] ?? ''), 'the server did not start')
      await tool('Browser')
      const address = pane.getByRole('textbox', { name: 'Address' })
      await address.fill(`127.0.0.1:${port}`)
      await address.press('Enter')
      await pane.getByRole('tab', { name: /Directory listing/ }).waitFor()
    },
  }
}
