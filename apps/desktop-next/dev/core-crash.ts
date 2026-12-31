import { strict as assert } from 'node:assert'
import { inSession } from './hash'
import { execFileSync } from 'node:child_process'
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { dirname, join, resolve } from 'node:path'
import { startFake } from './fake/server'
import { launch, needScreen } from './launch'

// What a crash of a real engine does to the messages that wait: `npm run build`, then
//   NEXUS_HOST_BINARY=<nexus-host> NEXUS_FAKE_CLAUDE=<fake-claude> npx tsx dev/core-crash.ts
// The engine goes on by itself with the turn it lost. They stay above the message box, with their words and in their
// order, and follow that turn (nexus-workbench/src/kept_line.rs).
const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
const agent = resolve(process.env.NEXUS_FAKE_CLAUDE ?? join(dirname(host), 'fake-claude'))
needScreen()
const fake = await startFake()
let sockets = ''
/** The agent of the turns that start from now on. `slow`: how long one with that word takes. */
const claude = (home: string, slow: number) =>
  writeFile(join(home, 'bin', 'claude'), `#!/bin/sh\nexport FAKE_CLAUDE_SLOW_MS=${slow}\nexec '${process.execPath}' '${join(import.meta.dirname, 'core-agent.mjs')}' '${agent}' "$@"\n`, { mode: 0o755 })
const { app, page, home, close } = await launch(fake.at('empty'), '/', async (home) => {
  await mkdir(join(home, 'bin'))
  await claude(home, 30_000)
  // A socket's path has a length limit, which a long TMPDIR passes. A socket takes no room.
  sockets = await mkdtemp('/tmp/ne-')
  return { NEXUS_HOST_BINARY: host, PATH: `${join(home, 'bin')}:/usr/bin:/bin`, XDG_RUNTIME_DIR: sockets }
})
const engine = async () => Number(await readFile(join(home, 'nexus', 'run', 'host.lock'), 'utf8').catch(() => ''))
const project = join(home, 'bakery')
await mkdir(project)
await writeFile(join(project, 'README.md'), '# Bakery\n')
const git = (...a: string[]) => execFileSync('git', ['-c', 'user.name=T', '-c', 'user.email=t@example.com', ...a], { cwd: project, stdio: 'ignore', env: { ...process.env, HOME: home } })
git('init', '-b', 'main')
git('add', '.')
git('commit', '-m', 'First')
await app.evaluate(({ dialog }, folder) => {
  dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] })
  dialog.showMessageBox = (() => Promise.resolve({ response: 1, checkboxChecked: false })) as never
}, project)
page.setDefaultTimeout(20_000)
const box = page.locator('main textarea:not([inert] *)').last()
const say = async (text: string) => {
  await box.fill(text)
  await box.press('Enter')
}
const log = page.getByRole('log')
const list = page.getByRole('list', { name: 'Queued messages' })
const sent = (text: string) => log.getByText(text, { exact: true }).count()
/** Kills the engine as a crash does, and waits for the new one. */
async function crash() {
  const old = await engine()
  assert.ok(old > 0, 'no engine')
  process.kill(old, 'SIGKILL')
  for (let at = 0; at < 200; at++) {
    const now = await engine()
    if (now > 0 && now !== old) return
    await page.waitForTimeout(100)
  }
  throw new Error('No new engine came.')
}
const waits = async (...texts: string[]) => {
  await list.getByText(texts.at(-1)!, { exact: true }).waitFor()
  // Before the words comes the row's place, after them its buttons.
  assert.deepEqual((await list.getByRole('listitem').allInnerTexts()).map((text) => text.trim().split('\n').find((line) => !/^\d+$/.test(line))), texts)
}
// The one of the open card: with two requests, each row above it has one too.
const allow = page.getByRole('group', { name: /wants to/ }).getByRole('button', { name: /^Allow( Ctrl.*)?$/ })
let ok = true
try {
  await page.getByText('What should we build?').waitFor()
  await page.getByRole('button', { name: 'Open a folder' }).click()
  await page.getByRole('main').getByRole('button', { name: 'bakery' }).waitFor()
  // In Auto, the default, the agent's browser asks for no site. Ask first, to see that the engine asks for one.
  await page.getByRole('main').getByRole('button', { name: /^Permissions: / }).first().click()
  await page.getByRole('menuitemcheckbox', { name: /^Ask first/ }).click()
  await page.getByRole('main').getByRole('button', { name: /^Permissions: Ask first/ }).first().waitFor()
  await say('slow')
  await inSession(page)
  await page.getByRole('button', { name: 'Stop', exact: true }).waitFor()
  for (const text of ['first waiting', 'second waiting', 'third waiting']) {
    await box.fill(text)
    await box.press('Control+Enter')
    await list.getByText(text).waitFor()
  }
  // A turn in which the agent did nothing yet waits for the person after a crash (nexus-workbench/src/untaken.rs).
  await log.getByText('Message 1 of this session.').waitFor()
  // The engine goes on by itself with the turn it lost.
  await claude(home, 500)
  await crash()
  // The turn that goes on asks to run its `echo hi`. Until it is over, all wait.
  await allow.waitFor()
  await waits('first waiting', 'second waiting', 'third waiting')
  await mkdir('out/smoke', { recursive: true })
  await page.screenshot({ path: 'out/smoke/crash-waiting.png' })
  await page.waitForTimeout(3_000)
  for (const text of ['first waiting', 'second waiting', 'third waiting']) assert.equal(await sent(text), 0, `${text} overtook the turn`)
  console.log('✓ three waiting messages are there after a crash of the engine, in order')

  await list.getByRole('listitem').nth(2).getByRole('button', { name: 'Remove' }).click()
  await page.reload()
  await waits('first waiting', 'second waiting')
  console.log('✓ one taken away stays away after a reload, and the others stay')

  // The card does not take a press right after it came (the aim guard).
  await allow.waitFor()
  await page.waitForTimeout(1_000)
  await allow.click()
  await log.getByText('second waiting', { exact: true }).waitFor()
  await list.waitFor({ state: 'detached' })
  await page.waitForTimeout(3_000)
  for (const text of ['first waiting', 'second waiting']) assert.equal(await sent(text), 1, `${text} not once`)
  assert.equal(await sent('third waiting'), 0)
  const text = await log.innerText()
  assert.ok(text.indexOf('first waiting') < text.indexOf('second waiting'), 'order')
  console.log('✓ they follow the turn once it is over, once each, in order')

  // The turn that goes on calls at once, while the app connects to the new engine.
  let opened = 0
  const site = createServer((_, answer) => answer.setHeader('content-type', 'text/html').end(`<title>The bakery ${opened}</title>Rye`))
  await new Promise<void>((done) => site.listen(0, '127.0.0.1', done))
  const address = `http://127.0.0.1:${(site.address() as AddressInfo).port}/`
  for (let round = 1; round <= 3; round++) {
    opened = round
    // The agent has said something, and its turn goes on until the crash: so the engine always goes on with it, and this
    // agent is not the one that finds `browse-next`.
    await say(`stay at round ${round}`)
    await log.getByText(`Still at round ${round}.`).waitFor()
    await writeFile(join(home, 'browse-next'), address)
    await crash()
    // The engine asks for the site as an approval of the session (nexus-workbench browser_routing/gate.rs). Allow is for
    // this one call, so each round asks.
    const words = /^Let the agent use the websites on this computer/
    const card = page.getByRole('group', { name: /wants to use/ }).getByText(words)
    const tells = async (error: Error) => {
      throw new Error(`round ${round}: ${error.message}\nThe tool said ${await readFile(join(home, 'browsed.json'), 'utf8').catch(() => 'nothing yet')}`)
    }
    const shown = page.getByRole('tab', { name: `The bakery ${round}` })
    await page.getByText(words).first().waitFor({ timeout: 45_000 }).catch(tells)
    // The command of the turn may wait too, and be the card that is open. Then this one is a row above it.
    await page.waitForTimeout(1_000)
    if (!(await card.isVisible())) await page.getByRole('button', { name: 'Review' }).click()
    await card.waitFor().catch(tells)
    await page.waitForTimeout(1_000)
    await allow.click()
    // A closed pane stays closed, with a dot on its button.
    if (round === 1) await page.keyboard.press('Control+Shift+B')
    await shown.waitFor().catch(tells)
    await allow.waitFor()
    await page.waitForTimeout(1_000)
    await allow.click()
    await page.getByLabel('Stop', { exact: true }).waitFor({ state: 'detached' })
    await rm(join(home, 'browsed.json'), { force: true })
  }
  site.close()
  console.log('✓ a page that the agent opens while the app connects again is in the Browser, three times')
} catch (error) {
  ok = false
  await mkdir('out/smoke', { recursive: true })
  await page.screenshot({ path: 'out/smoke/crash.png' })
  console.error(String((error as Error).stack ?? error).split('\n').slice(0, 14).join('\n'))
}
await close(async () => {
  const pid = await engine()
  if (pid > 0) {
    try {
      process.kill(pid)
    } catch {
      // It went with the app.
    }
  }
  await new Promise((done) => setTimeout(done, 1_000))
})
await rm(sockets, { recursive: true, force: true })
await fake.close()
process.exit(ok ? 0 : 1)
