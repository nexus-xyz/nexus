import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import { startFake } from './fake/server'
import { launch, needScreen } from './launch'
import { hashOf } from './hash'

// The news of a pull request, on a real engine: `npm run build`, then
//   NEXUS_HOST_BINARY=<nexus-host> NEXUS_FAKE_CLAUDE=<fake-claude> npx tsx dev/core-pulls.ts
// The engine reads it, and the app does not ask. The agent hears of a failed check only once the person turned that on.
// `gh` is dev/core-gh.mjs. It waits twice for the 30 s in which the engine does not read a second time after a turn.

const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
const agent = resolve(process.env.NEXUS_FAKE_CLAUDE ?? join(dirname(host), 'fake-claude'))
needScreen()
const fake = await startFake()
const { app, page, home, close } = await launch(fake.at('empty'), '/', async (home) => {
  const script = (name: string, ...run: string[]) => writeFile(join(home, 'bin', name), `#!/bin/sh\nexec ${run.map((one) => `'${one}'`).join(' ')} "$@"\n`, { mode: 0o755 })
  await mkdir(join(home, 'bin'))
  await script('claude', process.execPath, join(import.meta.dirname, 'core-agent.mjs'), agent)
  await script('gh', process.execPath, join(import.meta.dirname, 'core-gh.mjs'))
  for (const file of ['.profile', '.bash_profile', '.zprofile']) await writeFile(join(home, file), 'export PATH="$HOME/bin:$PATH"\n')
  return { NEXUS_HOST_BINARY: host, PATH: `${join(home, 'bin')}:/usr/bin:/bin` }
})
page.setDefaultTimeout(45_000)

const project = join(home, 'bakery')
const bare = join(home, 'bakery.git')
await mkdir(project)
await writeFile(join(project, 'README.md'), '# Bakery\n')
const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=Test', '-c', 'user.email=test@example.com', ...args], { cwd: project, stdio: 'ignore', env: { ...process.env, HOME: home } })
git('init', '-b', 'main')
// For the app's own commit.
git('config', 'user.name', 'Test')
git('config', 'user.email', 'test@example.com')
git('add', '.')
git('commit', '-m', 'First')
git('init', '--bare', '-b', 'main', bare)
git('remote', 'add', 'origin', bare)
git('push', '-u', 'origin', 'main')
git('remote', 'set-head', 'origin', 'main')
await app.evaluate(({ dialog }, folder) => void (dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] })), project)

const box = page.locator('main textarea:not([inert] *)')
const say = async (text: string) => {
  await box.fill(text)
  await box.press('Enter')
}
/** Who read the pull request: the engine and the app ask for other fields. */
const reads = async () => (await readFile(join(home, 'gh.log'), 'utf8').catch(() => '')).split('\n').filter(Boolean).map((line) => ({ at: Number(line.split(' ')[0]), app: / number,title,url,state,isDraft,body,/.test(line) }))
const byEngine = async () => (await reads()).filter((one) => !one.app)
const until = async (check: () => Promise<boolean>, what: string, seconds = 40) => {
  for (const end = Date.now() + seconds * 1000; !(await check()); await page.waitForTimeout(200)) assert.ok(Date.now() < end, what)
}
const answer = async (more: object) => writeFile(join(home, 'gh.json'), JSON.stringify({ ...(JSON.parse(await readFile(join(home, 'gh.json'), 'utf8')) as object), ...more }))
const failed = (...names: string[]) => ({ checks: names.map((name) => ({ name, status: 'COMPLETED', conclusion: 'FAILURE', detailsUrl: `https://ci.example/${name}` })) })
/** A turn ends, and the engine reads again: not within 30 s of its last read. */
const turn = async (words: string) => {
  const last = (await byEngine()).at(-1)!.at
  await page.waitForTimeout(Math.max(0, last + 31_000 - Date.now()))
  await say(words)
  await until(async () => (await byEngine()).at(-1)!.at > last, 'the engine did not read again after a turn')
}
const row = page.getByRole('link', { name: /pull request/ }).or(page.getByRole('button', { name: /pull request/ })).or(page.getByRole('option', { name: /pull request/ })).first()
// The engine's words, or the app's when the switch reached the engine too late for this one (features/pull-request/watch.ts).
const heard = page.getByRole('log').getByText(/needs work|Fix pull request #1/)

try {
  await page.getByRole('button', { name: 'Open a folder' }).click()
  await page.getByRole('main').getByRole('button', { name: 'bakery' }).waitFor()
  // A file, because a branch with no work has no Open PR.
  await say('write the bread')
  await page.getByText(/^Worked for/).first().waitFor()
  const session = await hashOf(page)
  await page.getByRole('button', { name: 'Open PR' }).click()
  const form = page.getByRole('dialog')
  await form.getByRole('textbox', { name: 'Title' }).fill('Bread daily')
  await form.getByRole('button', { name: 'Open pull request' }).click()
  await page.getByRole('heading', { name: /#1 .*Bread daily/ }).waitFor()
  await until(async () => (await byEngine()).length > 0, 'the engine never read the pull request')
  // The page reads it once itself, when it opens.
  await until(async () => (await reads()).some((one) => one.app), 'the page did not read the pull request')
  await page.getByRole('button', { name: 'Squash and merge…' }).waitFor()
  await page.evaluate((to) => void (location.hash = to), session)
  const before = (await reads()).filter((one) => one.app).length
  console.log('ok    the engine reads a session’s new pull request')

  await answer(failed('lint'))
  await turn('and again')
  await until(async () => /a check failed/.test((await row.getAttribute('aria-label')) ?? ''), 'the sidebar does not say that a check failed')
  await page.waitForTimeout(2000)
  assert.equal(await heard.count(), 0, 'the agent was told, and nobody asked for that')
  assert.equal((await reads()).filter((one) => one.app).length, before, 'the app asked GitHub too')
  console.log('ok    a failed check comes by itself, and nothing goes to the agent')

  if (!(await page.getByRole('complementary', { name: 'Session tools' }).count())) await page.getByRole('button', { name: 'Show the side pane' }).click()
  const pane = page.getByRole('complementary', { name: 'Session tools' })
  const tab = pane.getByRole('tab', { name: /^Agents/ })
  if (await tab.count()) await tab.click()
  else {
    await page.getByRole('button', { name: 'Add a tool or a terminal' }).click()
    await page.getByRole('menuitem', { name: /^Agents/ }).click()
  }
  await pane.getByRole('switch', { name: 'Send automatically' }).click()
  await answer(failed('lint', 'types'))
  await turn('once more')
  await heard.first().waitFor()
  await page.waitForTimeout(2000)
  assert.equal(await heard.count(), 1, 'the agent was told more than once')
  console.log('ok    with "Send automatically" the agent hears of the next one, once')
} catch (error) {
  await page.screenshot({ path: 'out/core-pulls.png' })
  console.error(await readFile(join(home, 'gh.log'), 'utf8').catch(() => 'nobody asked gh'))
  throw error
} finally {
  await close(async () => {
    const pid = Number(await readFile(join(home, 'nexus', 'run', 'host.lock'), 'utf8').catch(() => ''))
    if (pid > 0) try { process.kill(pid) } catch {}
    await new Promise((done) => setTimeout(done, 1000))
  })
  await fake.close()
}
