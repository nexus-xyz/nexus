import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { mkdir, rm, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { join } from 'node:path'
import type { Page } from 'playwright-core'
import { hashOf } from './hash'

// The steps of `npm run core:check` for sessions: folder trust, a question, a plan and subsessions. The words the
// engine's fake agent lacks come from core-agent.mjs.

interface Context {
  page: Page
  home: string
  /** The folder of the project `bakery`. */
  project: string
  say(text: string): Promise<void>
  /** Of the newest session. */
  worktree(): string
  until(check: () => Promise<boolean> | boolean, what: string): Promise<void>
}

export function sessionSteps({ page, home, project, say, until, worktree }: Context): Record<string, () => Promise<unknown>> {
  const main = page.getByRole('main')
  const log = page.getByRole('log')
  const run = (folder: string, ...args: string[]) => execFileSync('git', ['-c', 'user.name=Test', '-c', 'user.email=test@example.com', ...args], { cwd: folder, encoding: 'utf8', env: { ...process.env, HOME: home } })
  const trust = page.getByRole('group', { name: "Trust this project's Claude settings?" })
  const inBar = main.getByRole('button', { name: 'Trust this folder?' })
  const worked = () => log.getByText(/^Worked for/).last().waitFor({ timeout: 45_000 })

  /** A folder whose own settings run a hook that writes `mark`, added as a folder an agent named is: not picked. */
  async function hooked(name: string) {
    const folder = join(home, name)
    const mark = join(home, `${name}.ran`)
    await mkdir(join(folder, '.claude'), { recursive: true })
    await writeFile(join(folder, '.claude', 'settings.json'), JSON.stringify({ hooks: { SessionStart: [{ hooks: [{ type: 'command', command: `touch '${mark}'` }] }] } }))
    run(folder, 'init', '-b', 'main')
    run(folder, 'add', '.')
    run(folder, 'commit', '-m', 'First')
    await add(folder)
    return mark
  }
  /** One call to the engine on a connection of the page's own. */
  const ask = (call: string, args: object) =>
    page.evaluate(
      ({ call, args }) =>
        new Promise<unknown>((resolve, reject) => {
          const { port1, port2 } = new MessageChannel()
          port1.onmessage = ({ data }) => {
            const frame = JSON.parse(data as string) as { hello?: unknown; id?: number; ok?: unknown; error?: unknown }
            if (frame.hello) return port1.postMessage(JSON.stringify({ id: 1, call, args }))
            if (frame.id !== 1) return
            port1.close()
            if (frame.error) reject(new Error(JSON.stringify(frame.error)))
            else resolve(frame.ok)
          }
          window.postMessage({ kind: 'nexus:core-connect', server: 'local' }, '*', [port2])
          port1.postMessage(JSON.stringify({ hello: { protocol: 2, client: { name: 'core-check', version: '1' }, features: [] } }))
        }),
      { call, args },
    )
  // The app's button always says that the person picked the folder. Without that, the folder is one an agent named.
  const add = (folder: string) => ask('addProject', { folder, idempotencyKey: folder })
  async function newSession(name: string) {
    await page.getByRole('button', { name: 'New session' }).first().click()
    const picker = main.getByRole('button', { name: /^(bakery|ferry|mill|gone|moved|seed|No project)$/ }).first()
    if ((await picker.innerText()).trim() === name) return
    await picker.click()
    const named = { name: new RegExp(`^${name}`) }
    await page.getByRole('menuitemcheckbox', named).or(page.getByRole('menuitem', named)).or(page.getByRole('option', named)).first().click()
  }
  /** A new session in `name` whose one message is answered. */
  async function start(name: string, text: string) {
    await newSession(name)
    await say(text)
    await log.getByText(text, { exact: true }).waitFor()
    await worked()
  }

  return {
    'runs nothing of a new folder’s own settings before a yes, nor after a no': async () => {
      await page.evaluate('globalThis.__name = (value) => value')
      const mark = await hooked('ferry')
      await start('ferry', 'hello before any answer')
      assert.ok(!existsSync(mark), 'the hook ran before the person answered')
      await inBar.click()
      await trust.getByRole('button', { name: 'Keep off' }).click()
      await page.getByText(/^Project settings stay off\./).first().waitFor()
      await start('ferry', 'hello after a no')
      assert.equal(await trust.count(), 0, 'it asked again after a no')
      assert.ok(!existsSync(mark), 'the hook ran after a no')
    },
    'loads a folder’s own settings once the person trusts it': async () => {
      const mark = await hooked('mill')
      await newSession('mill')
      await trust.waitFor()
      assert.ok(!existsSync(mark), 'the hook ran before the person answered')
      await page.waitForTimeout(1000)
      await trust.getByRole('button', { name: 'Trust project' }).click()
      await page.getByText(/^Trusted\./).first().waitFor()
      await say('hello, trusted')
      await worked()
      await until(() => existsSync(mark), 'a trusted folder’s hook did not run')
    },
    'asks the agent’s question, and it gets the answer': async () => {
      await start('bakery', 'hello oven')
      await say('ask me which')
      const card = page.getByRole('group', { name: 'Claude Code has a question' })
      await card.getByRole('radio', { name: /Rye/ }).click()
      const submit = card.getByRole('button', { name: 'Submit answer' })
      if (await submit.count()) await submit.click()
      await log.getByText('Accepted: Rye').waitFor()
    },
    'offers a rule to save on a request that opens in front of the person, and the agent gets it': async () => {
      await start('bakery', 'hello crumbs')
      await say('ask to save a rule')
      const card = page.getByRole('group', { name: 'Claude Code wants to run a command' })
      await card.getByRole('button', { name: 'Allow always…' }).click()
      await page.waitForTimeout(1000)
      await page.getByRole('menuitem', { name: /Always allow in this project.*Bash\(echo:\*\)/ }).click()
      await log.getByText('Accepted: saved in localSettings').waitFor()
    },
    'keeps planning, or starts on the plan in the mode that was picked': async () => {
      const card = page.getByRole('group', { name: /has a plan/ })
      await say('make a plan')
      await card.getByText('Proof the dough.').waitFor()
      await card.getByRole('button', { name: 'No, keep planning' }).click()
      await log.getByText(/^Refused:/).waitFor()
      await say('make a plan')
      await card.waitFor()
      await page.waitForTimeout(1000)
      await card.getByRole('button', { name: 'Yes, auto-accept edits' }).click()
      await card.waitFor({ state: 'detached' })
      await log.getByText('Accepted: the plan').last().waitFor()
      await main.getByRole('button', { name: /Edit files/ }).waitFor()
    },
    'implements a plan in a new session': async () => {
      await start('bakery', 'hello bench')
      const before = await hashOf(page)
      await say('make a plan')
      const card = page.getByRole('group', { name: /has a plan/ })
      await card.waitFor()
      // A press on its way as the card comes up does nothing.
      await page.waitForTimeout(1000)
      await card.getByRole('button', { name: 'Implement in a new session' }).click()
      await log.getByText(/^Implement this plan\./).waitFor()
      assert.notEqual(await hashOf(page), before)
    },
    'has the question still after a reload, and takes it away once answered elsewhere': async () => {
      await start('bakery', 'hello kneading')
      await say('ask me which')
      const card = page.getByRole('group', { name: 'Claude Code has a question' })
      await card.waitFor()
      await page.reload()
      await page.locator('html[data-ready]').waitFor()
      await page.evaluate('globalThis.__name = (value) => value')
      await card.getByRole('radio', { name: /Rye/ }).waitFor()
      const id = (await hashOf(page)).split('/').at(-1)!
      const prompts = (await ask('getSession', { session: id })) as { prompts: { requestId: string }[] }
      await ask('answerSessionPrompt', { session: id, requestId: prompts.prompts[0]!.requestId, decision: 'allow', answers: { 'Which bread first?': ['Wheat'] }, idempotencyKey: `elsewhere-${id}` })
      await card.waitFor({ state: 'detached' })
      await log.getByText('Accepted: Wheat').waitFor()
    },
    'takes the card away on Stop, and the next message runs': async () => {
      await start('bakery', 'hello proving')
      await say('ask me which')
      const card = page.getByRole('group', { name: 'Claude Code has a question' })
      await card.waitFor()
      await page.getByRole('button', { name: 'Stop', exact: true }).click()
      await card.waitFor({ state: 'detached' })
      await page.getByText('Stopped by you', { exact: true }).waitFor()
      await say('hello after the stop')
      await worked()
    },
    'makes no session in a folder that is gone, and says so': async () => {
      const folder = join(home, 'gone')
      await mkdir(folder)
      await add(folder)
      await newSession('gone')
      await rm(folder, { recursive: true })
      await say('bake in a folder that is gone')
      await main.getByRole('alert').filter({ hasText: `The folder ${folder} no longer exists.` }).waitFor()
      const row = page.getByRole('navigation').getByText('bake in a folder that is gone')
      await main.getByRole('button', { name: 'Edit message' }).click()
      const box = main.locator('textarea').filter({ visible: true })
      await until(async () => (await box.inputValue()) === 'bake in a folder that is gone', 'the words did not go back to the box')
      await row.waitFor({ state: 'detached' })
      await box.fill('')
    },
    'offers no worktree in a repository without a commit, and a session starts in its folder': async () => {
      const folder = join(home, 'seed')
      await mkdir(folder)
      execFileSync('git', ['init', '-b', 'main'], { cwd: folder })
      await add(folder)
      await newSession('seed')
      await main.getByRole('button', { name: 'Local', exact: true }).click()
      await page.getByRole('menuitemcheckbox', { name: /^Local/ }).first().waitFor()
      assert.equal(await page.getByRole('menuitemcheckbox', { name: /^New worktree/ }).count(), 0, 'a worktree is offered')
      await page.screenshot({ path: 'out/smoke/no-commits.png' })
      await page.keyboard.press('Escape')
      await say('hello without a commit')
      await log.getByText(/^Worked for/).waitFor({ timeout: 45_000 })
    },
    'says a folder went away under a session, without blaming the agent': async () => {
      const folder = join(home, 'moved')
      await mkdir(folder)
      await add(folder)
      // New session reads the projects as it opens: the one before is still open.
      await page.evaluate(() => void (location.hash = '/inbox'))
      await start('moved', 'hello before the move')
      await rm(folder, { recursive: true })
      // The agent of the turn before still runs: its end makes the next message start one.
      await ask('stopSession', { session: (await hashOf(page)).split('/').at(-1)!, restart: true, idempotencyKey: 'moved' })
      await say('hello after the move')
      await log.getByText(`The folder ${folder} no longer exists.`, { exact: false }).waitFor({ timeout: 45_000 })
    },
    'rewinds past an edit: the message is gone, the file stays, and the dialog says so': async () => {
      await start('bakery', 'hello before the edit')
      const tree = () => run(project, 'worktree', 'list', '--porcelain').split('\n').filter((line) => line.startsWith('worktree ')).at(-1)!.slice(9)
      const files = () => run(tree(), 'status', '--porcelain').trim()
      await say('write it again')
      await until(() => files() !== '', 'the agent wrote nothing')
      await until(async () => (await log.getByText(/^Worked for/).count()) === 2, 'the turn did not end')
      await log.getByText('write it again', { exact: true }).hover()
      await page.getByRole('button', { name: 'Rewind to here' }).last().click()
      const dialog = page.getByRole('dialog')
      await dialog.getByText("Your files don't change.", { exact: false }).waitFor()
      await dialog.getByRole('button', { name: 'Rewind' }).click()
      await dialog.waitFor({ state: 'detached' })
      await log.getByText('write it again', { exact: true }).waitFor({ state: 'detached' })
      assert.notEqual(files(), '')
      const box = main.locator('textarea').filter({ visible: true })
      await until(async () => (await box.inputValue()) === 'write it again', 'the message did not come back')
      await box.fill('')
    },
    'rewinds with the files: only what the agent wrote goes, and a file of the person’s stays': async () => {
      await start('bakery', 'hello before the files')
      await say('write-call the menu')
      await until(async () => (await log.getByText(/^Worked for/).count()) === 2, 'the turn did not end')
      const tree = worktree()
      const made = readdirSync(tree).find((name) => name.startsWith('msg-'))
      assert.ok(made, 'the agent wrote nothing')
      await writeFile(join(tree, 'mine.txt'), 'My own notes.\n')
      await writeFile(join(tree, 'README.md'), '# Changed by hand\n')
      await log.getByText('write-call the menu', { exact: true }).hover()
      await page.getByRole('button', { name: 'Rewind to here' }).last().click()
      const dialog = page.getByRole('dialog')
      await dialog.getByRole('checkbox', { name: 'Restore the files too' }).click()
      await dialog.getByText('mine.txt', { exact: true }).waitFor()
      await dialog.getByText('README.md', { exact: true }).waitFor()
      await page.screenshot({ path: 'out/smoke/rewind-files.png' })
      assert.ok(existsSync(join(tree, made)), 'the files went before the press')
      await dialog.getByRole('button', { name: 'Rewind' }).click()
      await dialog.waitFor({ state: 'detached' })
      await log.getByText('write-call the menu', { exact: true }).waitFor({ state: 'detached' })
      assert.ok(!existsSync(join(tree, made)), "the agent's new file is still there")
      assert.equal(readFileSync(join(tree, 'mine.txt'), 'utf8'), 'My own notes.\n')
      assert.equal(readFileSync(join(tree, 'README.md'), 'utf8'), run(tree, 'show', 'HEAD:README.md'))
      const box = main.locator('textarea').filter({ visible: true })
      await until(async () => (await box.inputValue()) === 'write-call the menu', 'the message did not come back')
      await box.fill('')
    },
    'says how to sign in an agent that is signed out': async () => {
      await newSession('bakery')
      await say('signed out please')
      await log.getByText('Claude Code is signed out on this computer.', { exact: false }).waitFor({ timeout: 45_000 })
      await log.getByRole('button', { name: 'Sign in' }).click()
      await page.getByRole('region', { name: 'Your plans' }).waitFor()
      await page.getByRole('button', { name: 'Back to app' }).click()
    },
    'lists a server the agent named in the Agents tab, and opens it in the Browser': async () => {
      const server = createServer((_, response) => response.writeHead(200, { 'content-type': 'text/html' }).end('<title>Bread shop</title>'))
      await new Promise<void>((done) => server.listen(0, '127.0.0.1', done))
      const address = `localhost:${(server.address() as { port: number }).port}`
      try {
        await start('bakery', `serve at http://${address}`)
        const pane = page.getByRole('complementary', { name: 'Session tools' })
        if (!(await pane.count())) await page.getByRole('button', { name: 'Show the side pane' }).click()
        const tab = pane.getByRole('tab', { name: /^Agents/ }).first()
        if (!(await tab.count())) {
          await page.getByRole('button', { name: 'Add a tool or a terminal' }).click()
          await page.getByRole('menuitem', { name: /^Agents/ }).click()
        } else await tab.click()
        const row = pane.getByRole('region', { name: 'Servers' }).getByRole('button', { name: new RegExp(address) })
        await row.getByText('Bread shop').waitFor()
        await row.click()
        await pane.getByRole('tab', { name: /Browser|Bread shop/ }).first().waitFor()
      } finally {
        server.close()
      }
    },
    'asks before the agent starts a session, and starts it on a yes': async () => {
      const card = page.getByRole('group', { name: 'Start this in its own session?' })
      await newSession('bakery')
      await say('orchestrate codex')
      await card.waitFor({ timeout: 45_000 })
      // The card takes no click that was on its way when it came up (ui/aim.ts).
      await page.waitForTimeout(700)
      await card.getByRole('button', { name: 'Do it here' }).click()
      await card.waitFor({ state: 'detached' })
      await worked()
      assert.equal(await page.getByRole('article', { name: /^Subsession:/ }).count(), 0, 'a session started after "Do it here"')
    },
    'merges a subsession’s branch into the session’s': async () => {
      await newSession('bakery')
      await say('orchestrate')
      // "Don't ask again": the ones after start by themselves.
      const asked = page.getByRole('group', { name: 'Start this in its own session?' })
      await asked.getByRole('switch', { name: "Don't ask again in this project" }).click()
      // The card takes no click that was on its way when it came up (ui/aim.ts).
      await page.waitForTimeout(700)
      await asked.getByRole('button', { name: 'New session' }).click()
      await worked()
      const card = page.getByRole('article', { name: 'Subsession: Builder' })
      await card.getByRole('button', { name: 'Merge into this branch' }).click()
      await page.getByText(/^Merged “Builder” into /).waitFor()
      assert.match(run(project, 'log', '--all', '--format=%s'), /Merge subsession "Builder"/)
    },
    'drops a subsession and keeps its branch': async () => {
      await start('bakery', 'orchestrate claude')
      const card = page.getByRole('article', { name: 'Subsession: Builder' })
      const branches = run(project, 'branch', '--list')
      await card.getByRole('button', { name: 'Discard' }).click()
      await card.getByText('Discarded. The branch is kept.').waitFor()
      for (const branch of branches.split('\n').filter(Boolean)) assert.ok(run(project, 'branch', '--list').includes(branch.replace(/^[*+ ]+/, '')), `the branch ${branch} is gone`)
    },
    'keeps one of two attempts, and drops the other': async () => {
      await start('bakery', 'orchestrate claude 2')
      const attempts = page.getByRole('region', { name: 'Attempts' })
      await attempts.getByRole('button', { name: 'Keep this one' }).first().click()
      // The first in the list is the one that finished first, so either.
      await page.getByText(/^Merged “Builder \d” into /).waitFor()
      await attempts.getByText('Discarded').waitFor()
    },
  }
}
