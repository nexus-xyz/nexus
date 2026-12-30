import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { appendFile, mkdir, readFile, rm, stat, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { existsSync, readFileSync } from 'node:fs'
import type { Page } from 'playwright-core'
import { hashOf } from './hash'

// Settings › Projects on the real engine: what is saved is what the engine gives back after a reload. Last of the
// steps, as it takes the project away.

export function settingsSteps({ page, home, project, say, worktree, until }: { page: Page; home: string; project: string; say(text: string): Promise<void>; /** Of the newest session. */ worktree(): string; until(check: () => Promise<boolean> | boolean, what: string): Promise<void> }) {
  const open = async (name: string) => {
    await page.evaluate(() => void (location.hash = '#/settings?section=projects'))
    await page.getByRole('main').getByRole('button', { name, exact: true }).click()
    await page.getByRole('textbox', { name: 'Name', exact: true }).waitFor()
  }
  const main = page.getByRole('main')
  /** The button is there only while something is not saved. */
  const save = async () => {
    const button = main.getByRole('button', { name: 'Save', exact: true })
    await button.click()
    // While it saves, the button is there and disabled.
    await button.waitFor({ state: 'detached' })
  }
  return {
    'removes the worktree of an archived session, and keeps its branch': async () => {
      await page.evaluate(() => void (location.hash = '#/'))
      await page.getByText('What should we build?').waitFor()
      // The app remembers how the last session of the project started, and an earlier step took the project's folder.
      await main.getByRole('button', { name: /^(Local|Worktree)$/ }).click()
      await page.getByRole('menuitemcheckbox', { name: /^New worktree/ }).click()
      await say('tidy me up')
      await page.getByRole('log').getByText(/^Worked for/).last().waitFor()
      const list = execFileSync('git', ['worktree', 'list', '--porcelain'], { cwd: project, encoding: 'utf8' }).split('\n\n')
      const tree = /^worktree (.+)$/m.exec(list.find((one) => /branch .*tidy-me-up/.test(one)) ?? '')?.[1]
      assert.ok(tree, 'the session has no worktree')
      const branch = readFileSync(join(readFileSync(join(tree, '.git'), 'utf8').trim().slice('gitdir: '.length), 'HEAD'), 'utf8').trim().slice('ref: refs/heads/'.length)
      await page.getByRole('navigation', { name: 'Sessions' }).getByRole('button', { name: /^tidy me up(,|$)/ }).first().click({ button: 'right' })
      await page.getByRole('menuitem', { name: /^Archive/ }).click()
      await page.evaluate(() => void (location.hash = '#/settings?section=projects&row=cleanup'))
      // Without a remote each commit counts as work that would be lost, and every worktree stays. After the steps with a
      // remote its main is ahead of ours, and the worktree came from there.
      const remote = execFileSync('git', ['remote'], { cwd: project, encoding: 'utf8' }).trim()
      if (!remote) execFileSync('git', ['update-ref', 'refs/remotes/origin/main', 'main'], { cwd: project })
      const on = main.getByRole('switch', { name: 'Session archived' })
      await on.click()
      await until(() => on.isChecked(), 'the rule was not saved')
      assert.ok(existsSync(tree), 'it went before its time')
      // The engine looks a minute after it starts, so it starts again here.
      process.kill(Number(await readFile(join(home, 'nexus', 'run', 'host.lock'), 'utf8')))
      for (let at = 0; existsSync(tree); at++) {
        // What the worktrees' list says of it is why the engine keeps it.
        if (at >= 120) {
          const git = (...args: string[]): string => execFileSync('git', args, { cwd: tree, encoding: 'utf8' }).trim()
          assert.fail(`the worktree is still there. status: ${git('status', '--short')} / not on a remote: ${git('log', '--oneline', 'HEAD', '--not', '--remotes')}`)
        }
        await page.waitForTimeout(1000)
      }
      assert.ok(execFileSync('git', ['branch', '--list', branch], { cwd: project, encoding: 'utf8' }).includes(branch), 'its branch is gone')
    },
    'gives the person’s own MCP servers to the next agent, and keeps their values in the credential store alone': async () => {
      const dialog = page.getByRole('dialog')
      const value = 'made-up-bakery-key'
      const holds = () => execFileSync('sh', ['-c', 'grep -rlsF -- "$1" "$2" || true', 'sh', value, home], { encoding: 'utf8' }).split('\n').filter(Boolean)
      const given = async () => JSON.parse(await readFile(join(home, 'agent-servers.json'), 'utf8').catch(() => '{}')) as { servers?: Record<string, unknown>; values?: string[] }
      const start = async (text: string) => {
        await page.getByRole('button', { name: 'Back to app' }).click()
        await page.evaluate(() => void (location.hash = '#/'))
        await page.getByText('What should we build?').waitFor()
        await rm(join(home, 'agent-servers.json'), { force: true })
        await say(text)
        await page.getByRole('log').getByText(/^Worked for/).last().waitFor()
      }
      const go = () => page.evaluate(() => void (location.hash = '#/settings?section=mcp'))
      await go()
      await main.getByRole('button', { name: 'Add server' }).click()
      await dialog.getByRole('radio', { name: 'URL' }).click()
      await dialog.getByRole('textbox', { name: 'Name', exact: true }).fill('orders')
      await dialog.getByRole('textbox', { name: 'URL' }).fill('https://127.0.0.1:9/mcp')
      await dialog.getByRole('button', { name: 'Add header' }).click()
      await dialog.getByRole('textbox', { name: 'Name of the header' }).fill('Authorization')
      await dialog.getByLabel('Value of Authorization').fill(value)
      await dialog.getByRole('button', { name: 'Add server' }).click()
      await dialog.waitFor({ state: 'detached' })
      await main.getByRole('switch', { name: 'orders' }).waitFor()
      // On Linux the engine's store is this file, that only the person can read, apart from the app's sign-in. No log, no settings and no page has it.
      const store = join(home, 'config', 'xyz.nexus.desktop-electron', 'engine', 'vault.json')
      assert.deepEqual(holds(), [store])
      assert.equal((await stat(store)).mode & 0o077, 0, 'others can read the values')
      assert.ok(!(await page.content()).includes(value), 'the value is on the page')
      // A new engine has the value too.
      process.kill(Number(await readFile(join(home, 'nexus', 'run', 'host.lock'), 'utf8')))
      await start('what is ordered')
      const first = await given()
      assert.ok(first.servers?.orders, `the agent got ${Object.keys(first.servers ?? {}).join(', ') || 'no servers'}`)
      assert.ok(!JSON.stringify(first.servers).includes(value), 'the value stands in the arguments of the agent')
      assert.ok(first.values?.length, 'the agent did not get the value')
      await go()
      await main.getByRole('switch', { name: 'orders' }).click()
      await until(async () => !(await main.getByRole('switch', { name: 'orders' }).isChecked()), 'it stayed on')
      await start('and now')
      assert.ok(!(await given()).servers?.orders, 'the agent got a server that is off')
      await go()
      await main.getByRole('button', { name: 'Delete orders' }).click()
      await dialog.getByRole('button', { name: 'Delete' }).click()
      await main.getByText('No servers yet').waitFor()
      await rm(join(home, 'agent-servers.json'), { force: true })
      assert.deepEqual(holds(), [], 'the value outlived its server')
      await page.evaluate(() => void (location.hash = '#/settings?section=projects'))
    },
    'adds an MCP server of the catalog, runs nothing by itself, and keeps its value in the credential store alone': async () => {
      const value = 'made-up-catalog-key'
      const holds = () => execFileSync('sh', ['-c', 'grep -rlsF -- "$1" "$2" || true', 'sh', value, home], { encoding: 'utf8' }).split('\n').filter(Boolean)
      // The server's command, which leaves a mark when anything runs it.
      const ran = join(home, 'npx-ran')
      await writeFile(join(home, 'bin', 'npx'), `#!/bin/sh\ntouch '${ran}'\n`, { mode: 0o755 })
      await page.evaluate(() => void (location.hash = '#/settings?section=catalog&row=mcp'))
      await main.getByRole('button', { name: 'Sentry' }).click()
      await main.getByText('npx -y @sentry/mcp-server@latest --host sentry.example.com').waitFor()
      await page.evaluate(() => void (location.hash = '#/settings?section=mcp'))
      await main.getByText('No servers yet').waitFor()
      await page.evaluate(() => void (location.hash = '#/settings?section=catalog&row=mcp'))
      await main.getByRole('button', { name: 'Sentry' }).click()
      await main.getByLabel('Environment variable SENTRY_ACCESS_TOKEN').fill(value)
      await page.waitForTimeout(500)
      await main.getByRole('button', { name: 'Add to Nexus' }).click()
      await main.getByText('Added as sentry.').waitFor()
      assert.deepEqual(holds(), [join(home, 'config', 'xyz.nexus.desktop-electron', 'engine', 'vault.json')])
      assert.ok(!(await page.content()).includes(value), 'the value is on the page')
      await main.getByRole('button', { name: 'Open MCP servers' }).click()
      await main.getByRole('switch', { name: 'sentry', checked: true }).waitFor()
      assert.ok(!existsSync(ran), 'adding it ran it')
      await main.getByRole('button', { name: 'Delete sentry' }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Delete' }).click()
      await main.getByText('No servers yet').waitFor()
      assert.deepEqual(holds(), [], 'the value outlived its server')
      await rm(join(home, 'bin', 'npx'))
    },
    'imports an MCP server of another agent, without its key and without a change to that agent’s file': async () => {
      const key = 'made-up-other-agent-key'
      const file = join(home, '.cursor', 'mcp.json')
      const before = JSON.stringify({ mcpServers: { tickets: { command: 'npx', args: ['-y', 'tickets-mcp', `--token=${key}`], env: { TICKETS_KEY: key } }, wiki: { url: 'https://127.0.0.1:9/mcp' } } })
      await mkdir(join(home, '.cursor'), { recursive: true })
      await writeFile(file, before)
      const changed = (await stat(file)).mtimeMs
      await page.evaluate(() => void (location.hash = '#/settings?section=bring-setup'))
      await main.getByText('npx -y tickets-mcp', { exact: true }).waitFor()
      assert.ok(!(await main.getByRole('checkbox', { name: 'Import tickets' }).isChecked()), 'it was picked for the person')
      await main.getByRole('checkbox', { name: 'Import tickets' }).click()
      await main.getByRole('button', { name: 'Import 1' }).click()
      await main.getByText('tickets: added to your MCP servers. Add a value for TICKETS_KEY there.').waitFor()
      assert.ok(!(await page.content()).includes(key), 'the key is on the page')
      assert.deepEqual(execFileSync('sh', ['-c', 'grep -rlsF -- "$1" "$2" || true', 'sh', key, home], { encoding: 'utf8' }).split('\n').filter(Boolean), [file])
      assert.deepEqual([await readFile(file, 'utf8'), (await stat(file)).mtimeMs], [before, changed], 'the other agent’s file changed')
      await main.getByRole('button', { name: 'Open MCP servers' }).click()
      await main.getByRole('switch', { name: 'tickets' }).waitFor()
      assert.equal(await main.getByRole('switch', { name: 'wiki' }).count(), 0, 'it added one that was not picked')
      await main.getByRole('button', { name: 'Delete tickets' }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Delete' }).click()
      await main.getByText('No servers yet').waitFor()
      await rm(join(home, '.cursor'), { recursive: true })
    },
    'shared notes: adds, edits, moves, imports, exports and deletes them, in files on this computer': async () => {
      const dialog = page.getByRole('dialog')
      const go = async () => {
        await page.evaluate(() => void (location.hash = '#/settings?section=shared-memory'))
        await main.getByRole('switch', { name: 'Shared memory' }).waitFor()
      }
      const button = (scope: typeof main, name: string) => scope.getByRole('button', { name, exact: true }).click()
      const more = async (of: string, what: string) => {
        await main.getByRole('button', { name: `Options for “${of}”` }).click()
        await page.getByRole('menuitem', { name: what }).click()
      }
      const file = join(home, '.claude', 'CLAUDE.md')
      await mkdir(join(home, '.claude'), { recursive: true })
      const theirs = 'Bread is weighed in grams.\n'
      const was = await readFile(file, 'utf8').catch(() => undefined)
      await writeFile(file, theirs)
      await go()
      const on = main.getByRole('switch', { name: 'Shared memory' })
      if (!(await on.isChecked())) await on.click()
      await main.getByText('No notes yet').waitFor()
      await button(main, 'Add note')
      await dialog.getByRole('textbox', { name: 'Note' }).fill('The oven is hot at six.')
      await button(dialog, 'Add note')
      await main.getByText('The oven is hot at six.').waitFor()
      await more('The oven is hot at six.', 'Edit')
      await dialog.getByRole('textbox', { name: 'Note' }).fill('The oven is hot at five.')
      await button(dialog, 'Save')
      await more('The oven is hot at five.', 'Move')
      await page.getByRole('combobox', { name: 'Move to' }).click()
      await page.getByRole('option', { name: /bakery/ }).first().click()
      await button(dialog, 'Move')
      await dialog.waitFor({ state: 'detached' })
      // In the whole run the project has a remote by now, and the note names that.
      await main.getByText(/bakery(\.git)? · You · /).waitFor()
      // What Claude Code remembers comes in, and its own file stays as it is.
      await button(main, 'Import')
      await button(dialog, 'Import')
      await main.getByText('Bread is weighed in grams.').waitFor()
      assert.equal(await readFile(file, 'utf8'), theirs)
      // A new engine has them all.
      process.kill(Number(await readFile(join(home, 'nexus', 'run', 'host.lock'), 'utf8')))
      await page.reload()
      await go()
      await main.getByText('The oven is hot at five.').waitFor()
      await button(main, 'Export')
      await dialog.getByRole('radio', { name: 'Markdown file' }).click()
      await button(dialog, 'Export')
      await page.getByText('Exported 2 notes', { exact: true }).waitFor()
      const saved = await readFile(`${project}-saved.md`, 'utf8')
      for (const text of ['The oven is hot at five.', 'Bread is weighed in grams.']) assert.ok(saved.includes(text), `the file does not have: ${text}`)
      await on.click()
      await button(dialog, 'Turn off')
      await main.getByText('Turn it on to see and add notes.', { exact: false }).waitFor()
      await on.click()
      await more('The oven is hot at five.', 'Delete')
      await button(dialog, 'Delete')
      await main.getByText('The oven is hot at five.').waitFor({ state: 'detached' })
      await button(main, 'Delete all')
      await button(dialog, 'Delete all')
      await main.getByText('No notes yet').waitFor()
      await on.click()
      await rm(`${project}-saved.md`)
      await (was === undefined ? rm(file) : writeFile(file, was))
      await page.evaluate(() => void (location.hash = '#/settings?section=projects'))
    },
    'saves a project’s name, setup, commands and pin on the engine, and has them after a reload': async () => {
      await open('bakery')
      await main.getByRole('textbox', { name: 'Name', exact: true }).fill('Bakery shop')
      await save()
      await main.getByRole('textbox', { name: 'Setup script' }).fill('echo ready')
      await save()
      await main.getByRole('button', { name: 'Add command' }).click()
      const command = page.getByRole('dialog', { name: 'Add a command' })
      await command.getByRole('textbox', { name: 'Name' }).fill('Test')
      await command.getByRole('textbox', { name: 'Command' }).fill('npm test')
      await command.getByRole('textbox', { name: 'Shortcut' }).press('Control+Alt+t')
      // Each system writes the keys its own way.
      const keys = await command.getByRole('textbox', { name: 'Shortcut' }).inputValue()
      assert.match(keys, /T$/)
      await command.getByRole('button', { name: 'Save' }).click()
      await main.getByText('npm test', { exact: true }).waitFor()
      await main.getByRole('switch', { name: 'Pinned' }).click()
      await until(() => main.getByRole('switch', { name: 'Pinned' }).isChecked(), 'the pin was not saved')
      await page.reload()
      await page.locator('html[data-ready]').waitFor()
      await page.evaluate('globalThis.__name = (value) => value')
      await open('Bakery shop')
      assert.equal(await main.getByRole('textbox', { name: 'Name', exact: true }).inputValue(), 'Bakery shop')
      assert.equal(await main.getByRole('textbox', { name: 'Setup script' }).inputValue(), 'echo ready')
      await main.getByText('npm test', { exact: true }).waitFor()
      await main.getByRole('button', { name: 'Edit Test' }).click()
      assert.equal(await page.getByRole('dialog').getByRole('textbox', { name: 'Shortcut' }).inputValue(), keys)
      await page.getByRole('dialog').getByRole('button', { name: 'Cancel' }).click()
      assert.equal(await main.getByRole('switch', { name: 'Pinned' }).isChecked(), true)
      // An archived project leaves the list and can come back.
      await main.getByRole('switch', { name: 'Archived' }).click()
      await until(() => main.getByRole('switch', { name: 'Archived' }).isChecked(), 'the project was not archived')
      await main.getByRole('button', { name: 'Projects', exact: true }).click()
      const put = main.getByRole('region', { name: 'Archived' })
      await put.getByRole('button', { name: 'Unarchive' }).click()
      await put.waitFor({ state: 'detached' })
      const listed = main.getByRole('region', { name: 'On this computer' })
      await listed.getByText('Setup script · 1 command').waitFor()
      await listed.getByText('Pinned').waitFor()
      await listed.getByRole('button', { name: /^Bakery shop/ }).click()
    },
    'starts at once in a project with a slow setup script, and says that it runs': async () => {
      const script = main.getByRole('textbox', { name: 'Setup script' })
      await script.fill('sleep 12 && touch ready')
      await save()
      await page.getByRole('button', { name: 'Back to app' }).click()
      await page.evaluate(() => void (location.hash = '#/'))
      await page.getByText('What should we build?').waitFor()
      await say('after the oven is hot')
      const log = page.getByRole('log')
      const message = log.getByText('after the oven is hot', { exact: true })
      await message.waitFor()
      const session = await hashOf(page)
      await log.getByText('Setting up the worktree').first().waitFor()
      await log.getByRole('button', { name: 'Stop setup' }).waitFor()
      await page.screenshot({ path: 'out/smoke/setup.png' })
      assert.ok(!existsSync(join(worktree(), 'ready')), 'the page waited for the script')
      assert.equal(await message.count(), 1)
      await log.getByText(/^Worked for/).waitFor()
      assert.ok(existsSync(join(worktree(), 'ready')), 'the agent did not wait for the script')
      assert.equal(await message.count(), 1, 'the message is there twice')
      assert.equal(await main.getByRole('alert').count(), 0, 'the box says an error')
      assert.equal(await hashOf(page), session)
      assert.equal(await page.getByRole('navigation', { name: 'Sessions' }).getByText('after the oven is hot').count(), 1, 'it started twice')
      await open('Bakery shop')
      await script.fill('echo ready')
      await save()
    },
    'keeps the settings of the background service, and never moves worktrees to the folder of the Nexus app': async () => {
      const file = join(home, 'config', 'xyz.nexus.desktop-electron', 'engine', 'settings.json')
      const kept = async () => JSON.parse(await readFile(file, 'utf8').catch(() => '{}')) as Record<string, unknown>
      const go = (address: string) => page.evaluate((to) => void (location.hash = `#/settings?section=${to}`), address)
      await go('subsessions')
      await main.getByRole('switch', { name: 'Use other agents' }).click()
      await until(async () => !(await main.getByRole('switch', { name: 'Use other agents' }).isChecked()), 'the switch did not change')
      await main.getByRole('combobox', { name: 'When an agent starts one' }).click()
      await page.getByRole('option', { name: 'Start a new session' }).click()
      await until(async () => (await kept()).subsessionsFirstStart === 'new', 'the engine did not keep how subsessions start')
      await go('hooks')
      await main.getByRole('button', { name: 'Add hook' }).click()
      const dialog = page.getByRole('dialog')
      await dialog.getByRole('textbox', { name: 'Command' }).fill('touch hook-ran')
      await dialog.getByRole('button', { name: 'Add hook' }).click()
      await dialog.waitFor({ state: 'detached' })
      await main.getByText('touch hook-ran').waitFor()
      await go('projects&row=branch-names')
      const prefix = main.getByRole('textbox', { name: 'Branch name prefix' })
      await prefix.fill('my team/')
      await prefix.press('Enter')
      await main.getByText('Not saved.', { exact: false }).waitFor()
      await prefix.fill('sam/')
      await save()
      const ours = join(home, 'nexus-electron')
      await main.getByText(join(ours, 'worktrees')).waitFor()
      await until(async () => (await kept()).branchPrefix === 'sam/', 'the engine did not keep how branch names start')
      assert.deepEqual(await kept().then(({ branchPrefix, worktreesDir, reviewsDir }) => ({ branchPrefix, worktreesDir, reviewsDir })), { branchPrefix: 'sam/', worktreesDir: join(ours, 'worktrees'), reviewsDir: join(ours, 'reviews') })
      // The folder picker of this check answers the bakery's folder.
      await main.getByRole('button', { name: 'Change the review folder' }).click()
      await main.getByRole('button', { name: 'Reset the review folder' }).click()
      await until(async () => (await kept()).reviewsDir === join(ours, 'reviews'), 'the review folder was not set back')
      await go('history')
      await main.getByRole('switch', { name: 'Show Claude Code and Codex conversations' }).click()
      await until(async () => (await kept()).localSessionHistory === true, 'the choice was not kept')
      await main.getByLabel('Search conversations').waitFor()
      // The next session follows them: its folder, its branch, and the hook at the end of its turn.
      await page.getByRole('button', { name: 'Back to app' }).click()
      await page.evaluate(() => void (location.hash = '#/'))
      await page.getByText('What should we build?').waitFor()
      await say('hello')
      await page.getByRole('log').getByText('hello', { exact: true }).waitFor()
      await page.getByRole('log').getByText(/^Worked for/).last().waitFor()
      await until(() => existsSync(join(worktree(), 'hook-ran')), 'the hook did not run in the folder of the session')
      assert.ok(worktree().startsWith(join(ours, 'worktrees')), `the session works in ${worktree()}`)
      const gitFolder = readFileSync(join(worktree(), '.git'), 'utf8').trim().slice('gitdir: '.length)
      assert.match(readFileSync(join(gitFolder, 'HEAD'), 'utf8'), /refs\/heads\/sam\//)
      await go('projects')
    },
    'clones a repository into the home folder, and says why one cannot be cloned': async () => {
      // Git takes this address from the bakery's own repository, so nothing leaves the computer. The other one answers nowhere.
      await appendFile(join(home, '.gitconfig'), `\n[url "${project}"]\n\tinsteadOf = https://github.com/acme/bread.git\n\tinsteadOf = https://github.com/acme/bread\n`)
      await page.getByRole('button', { name: 'Back to app' }).click()
      await page.getByRole('button', { name: 'New', exact: true }).click()
      await page.getByRole('menuitem', { name: 'Clone a repository…' }).click()
      const dialog = page.getByRole('dialog', { name: 'Clone a repository' })
      const source = dialog.getByRole('textbox', { name: 'Repository' })
      await source.fill('https://127.0.0.1:9/acme/nothing.git')
      await source.press('Enter')
      await dialog.getByRole('alert').waitFor()
      await source.fill('https://github.com/acme/bread')
      await dialog.getByRole('button', { name: 'Try again' }).click()
      await dialog.waitFor({ state: 'detached' })
      assert.equal(await readFile(join(home, 'bread', 'README.md'), 'utf8'), await readFile(join(project, 'README.md'), 'utf8'))
      // A new session waits in it.
      await main.getByRole('button', { name: 'bread', exact: true }).waitFor()
      await open('Bakery shop')
    },
    'takes a project away and leaves its folder': async () => {
      await main.getByRole('button', { name: 'Remove', exact: true }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Remove', exact: true }).click()
      // The pages of the last sessions stay in the document, unseen, and one of them names the project.
      await main.getByRole('heading', { name: 'Projects', exact: true }).waitFor()
      await until(async () => (await main.getByText('Bakery shop', { exact: true }).filter({ visible: true }).count()) === 0, 'the project is still listed')
      assert.ok(existsSync(join(project, 'README.md')), 'its folder went too')
    },
  }
}
