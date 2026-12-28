import { strict as assert } from 'node:assert'
import { inSession } from './hash'
import { execFileSync } from 'node:child_process'
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { startFake } from './fake/server'
import { _electron } from 'playwright-core'
import electron from 'electron'
import { launch, needScreen } from './launch'

// What Stop does with the messages that wait, on a real engine: `npm run build`, then
//   NEXUS_HOST_BINARY=<nexus-host> NEXUS_FAKE_CLAUDE=<fake-claude> npx tsx dev/core-stop.ts
// It passes on an engine with nexus #2845 and, by the app's own holds, on one without it (0.15.3-beta.6).
// Then quitting with "stop them", which goes the host's way, as the Browser's bar does. And what a waiting message
// does when the engine itself restarts (`SIGNAL=SIGKILL` for a crash): printed, not asserted, on an engine without
// #2845.
const host = process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host'
const agent = process.env.NEXUS_FAKE_CLAUDE ?? join(dirname(host), 'fake-claude')
needScreen()
const fake = await startFake()
let sockets = ''
const launched = await launch(fake.at('empty'), '/', async (home) => {
  await mkdir(join(home, 'bin'))
  // Quitting asks what the agents should do, as it does for a person who has not chosen.
  await writeFile(join(home, 'electron', 'desktop.json'), JSON.stringify({ shortcut: null, keepAgents: false, onboarding: 'done' }))
  await writeFile(join(home, 'bin', 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${join(import.meta.dirname, 'core-agent.mjs')}' '${agent}' "$@"\n`, { mode: 0o755 })
  // `slow-git` in the home folder: each call of git takes longer.
  await writeFile(join(home, 'bin', 'git'), `#!/bin/sh\n[ -e '${join(home, 'slow-git')}' ] && sleep 0.1\nexec /usr/bin/git "$@"\n`, { mode: 0o755 })
  // A socket's path has a length limit, which a long TMPDIR passes. A socket takes no room.
  sockets = await mkdtemp('/tmp/ne-')
  return { NEXUS_HOST_BINARY: host, PATH: `${join(home, 'bin')}:/usr/bin:/bin`, XDG_RUNTIME_DIR: sockets }
})
let { app, page } = launched
const { home, close, env } = launched
const enginePid = async () => Number(await readFile(join(home, 'nexus', 'run', 'host.lock'), 'utf8').catch(() => ''))
async function reopen() {
  app = await _electron.launch({ executablePath: electron as unknown as string, args: ['.'], env, timeout: 20_000 })
  page = await app.firstWindow()
  page.setDefaultTimeout(60_000)
  await page.locator('html[data-ready]').waitFor()
  // Whatever still works at the end is stopped, without a box that nobody can press.
  await app.evaluate(({ dialog }) => { dialog.showMessageBox = (() => Promise.resolve({ response: 1, checkboxChecked: false })) as never })
}
const project = join(home, 'bakery')
await mkdir(project)
await writeFile(join(project, 'README.md'), '# Bakery\n')
const git = (...a: string[]) => execFileSync('git', ['-c', 'user.name=T', '-c', 'user.email=t@example.com', ...a], { cwd: project, stdio: 'ignore', env: { ...process.env, HOME: home } })
git('init', '-b', 'main'); git('add', '.'); git('commit', '-m', 'First')
await app.evaluate(({ dialog }, folder) => { dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] }) }, project)
page.setDefaultTimeout(60_000)
const box = () => page.locator('main textarea:not([inert] *)')
const say = async (t: string) => { await box().fill(t); await box().press('Enter') }
/** For after this turn. */
const later = async (t: string) => { await box().fill(t); await box().press('Control+Enter') }
const log = () => page.getByRole('log')
const list = () => page.getByRole('list', { name: 'Queued messages' })
const stop = () => page.getByRole('button', { name: 'Stop', exact: true })
/** What the app says of a quit: how many agents the engine named, whether the person was asked, what was stopped. */
const told = (from: typeof app) => {
  for (const out of [from.process().stdout, from.process().stderr]) out?.on('data', (data) => { for (const line of String(data).split('\n')) if (line.includes('] quit: ')) console.log(`  ${line}`) })
}
/** Quits under a running turn with `waits` in line, answers "stop them", and looks again after a while. */
async function quitAndStop(waits: string) {
  await later(waits); await list().getByText(waits).waitFor()
  told(app)
  await app.evaluate(({ dialog }) => { dialog.showMessageBox = (() => Promise.resolve({ response: 1, checkboxChecked: false })) as never })
  const gone = app.waitForEvent('close')
  await app.evaluate(({ app }) => void setTimeout(() => app.quit(), 50))
  await gone
  await new Promise((done) => setTimeout(done, 6000))
  await reopen()
  await page.getByRole('link', { name: /^slow/ }).or(page.getByRole('button', { name: 'slow', exact: true })).or(page.getByRole('navigation').getByText('slow', { exact: true })).first().click()
  // The message before it waits too, when the agent did not have it yet.
  await page.getByText(/^\d messages? paused$/).waitFor()
  assert.equal(await stop().count(), 0, 'the agent works on')
  await list().getByText(waits).waitFor()
  assert.equal(await log().getByText(waits, { exact: true }).count(), 0, 'sent by the quit')
}
/** `words`: what waited, in its order. Each is sent once. */
async function goOn(...words: string[]) {
  await page.getByRole('button', { name: 'Resume' }).click()
  await list().waitFor({ state: 'detached' })
  // A message can be between the window and the engine for a moment, so nothing waits and nothing runs for a while.
  for (let quiet = 0; quiet < 4; await page.waitForTimeout(500)) {
    if (await stop().count()) await stop().waitFor({ state: 'detached' })
    quiet = await list().count() ? 0 : quiet + 1
  }
  for (const one of words) await log().getByText(one, { exact: true }).waitFor()
}
let ok = true
try {
  await page.getByText('What should we build?').waitFor()
  await page.getByRole('button', { name: 'Open a folder' }).click()
  await page.getByRole('main').getByRole('button', { name: 'bakery' }).waitFor()
  await say('slow')
  await inSession(page)
  await stop().waitFor()
  if (process.env.ONLY_RESTART) await say('hello')
  else {
  // Enter goes into the turn under way, and never shows as waiting.
  await page.evaluate(() => {
    const seen = window as unknown as { waited?: boolean }
    new MutationObserver(() => (seen.waited ||= !!document.querySelector('[aria-label="Queued messages"] li'))).observe(document.body, { childList: true, subtree: true })
  })
  await say('into this turn')
  await log().getByText('into this turn', { exact: true }).waitFor()
  assert.equal(await page.evaluate(() => (window as unknown as { waited?: boolean }).waited ?? false), false, 'it showed as waiting on its way')
  await stop().waitFor({ state: 'detached' })
  await page.waitForTimeout(2000)
  assert.equal(await log().getByText('into this turn', { exact: true }).count(), 1, 'into this turn not once')
  console.log('✓ Enter goes into the turn under way')
  // Pressed around the end of a turn it is in that turn or starts the next: there once, and nothing waits.
  for (const [at, wait] of [0, 60, 150, 300].entries()) {
    await say(`hello ${at}`)
    await stop().waitFor({ timeout: 5000 }).catch(() => {})
    await page.waitForTimeout(wait)
    await say(`close to the end ${at}`)
    await log().getByText(`close to the end ${at}`, { exact: true }).waitFor()
    await stop().waitFor({ state: 'detached' })
    if (at === 3) await page.waitForTimeout(2000)
    // This one and the one before. Older ones are far above the screen, and only rows near it are in the page.
    for (const one of at ? [at - 1, at] : [at]) assert.equal(await log().getByText(`close to the end ${one}`, { exact: true }).count(), 1, `close to the end ${one} not once, in round ${at}`)
  }
  assert.equal(await list().count(), 0)
  assert.equal(await page.getByText('can\'t take your message', { exact: false }).count(), 0)
  console.log('✓ a message sent as a turn ends is there once')
  await say('slow at first')
  await stop().waitFor()
  // Two wait; Stop; both stay; Resume sends both, in order.
  await later('first waiting'); await list().getByText('first waiting').waitFor()
  await later('second waiting'); await list().getByText('second waiting').waitFor()
  await box().press('Escape')
  await page.getByText('2 messages paused').waitFor()
  await page.waitForTimeout(5000)
  assert.equal(await log().getByText('first waiting', { exact: true }).count(), 0, 'the engine sent a waiting message by itself')
  console.log('✓ Stop holds two waiting messages')
  // After a reload they still wait.
  await page.reload()
  await page.getByText('2 messages paused').waitFor()
  await page.getByRole('button', { name: 'Resume' }).click()
  await log().getByText('second waiting', { exact: true }).waitFor()
  await list().waitFor({ state: 'detached' })
  await page.waitForTimeout(3000)
  for (const t of ['first waiting', 'second waiting']) assert.equal(await log().getByText(t, { exact: true }).count(), 1, `${t} not once`)
  let text = await log().innerText()
  assert.ok(text.indexOf('first waiting') < text.indexOf('second waiting'), 'order')
  console.log('✓ Resume sends both, once, in order')
  // A new message after Stop goes first, the waiting one follows.
  await say('slow again slow')
  await stop().waitFor()
  await later('third waiting'); await list().getByText('third waiting').waitFor()
  await box().press('Escape')
  await page.getByText('1 message paused').waitFor()
  await say('new after stop')
  await log().getByText('third waiting', { exact: true }).waitFor()
  await list().waitFor({ state: 'detached' })
  await page.waitForTimeout(3000)
  text = await log().innerText()
  assert.ok(text.indexOf('new after stop') < text.indexOf('third waiting'), 'the new one is not first')
  for (const t of ['new after stop', 'third waiting']) assert.equal(await log().getByText(t, { exact: true }).count(), 1, `${t} not once`)
  console.log('✓ a new message goes first, the waiting one follows')
  // Stop pressed at once after queuing, before the queue shows.
  await say('slow once more')
  await stop().waitFor()
  await later('raced'); await box().press('Escape')
  await page.getByText('1 message paused').waitFor()
  await page.waitForTimeout(4000)
  assert.equal(await log().getByText('raced', { exact: true }).count(), 0, 'raced message was sent')
  console.log('✓ Stop right after Enter holds it')
  await page.getByRole('button', { name: 'Resume' }).click()
  await list().waitFor({ state: 'detached' })
  // The same with Enter: Stop wins. The message is in the stopped turn or waits, and nothing starts by itself.
  await page.waitForTimeout(1500)
  if (await stop().count()) await stop().waitFor({ state: 'detached' })
  for (const [at, wait] of [0, 30, 120].entries()) {
    await say(`slow, stopped ${at}`)
    await stop().waitFor()
    await say(`pressed with Stop ${at}`)
    await page.waitForTimeout(wait)
    await box().press('Escape')
    await stop().waitFor({ state: 'detached' })
    await page.waitForTimeout(3000)
    assert.equal(await stop().count(), 0, `the agent started again after Stop (${at})`)
    const words = page.getByText(`pressed with Stop ${at}`, { exact: true })
    assert.equal(await words.count(), 1, `pressed with Stop ${at}: not there once`)
    const resume = page.getByRole('button', { name: 'Resume' })
    if (await resume.count()) {
      await resume.click()
      await list().waitFor({ state: 'detached' })
      await page.waitForTimeout(1500)
      if (await stop().count()) await stop().waitFor({ state: 'detached' })
    }
  }
  console.log('✓ Stop right after a message for the turn: it is there once, and nothing starts')
  // A message the person holds back stays held when the others go on.
  await say('slow and long')
  await stop().waitFor()
  await later('goes on'); await list().getByText('goes on').waitFor()
  await later('mine to keep'); await list().getByText('mine to keep').waitFor()
  await list().getByRole('listitem').filter({ hasText: 'mine to keep' }).getByRole('button', { name: 'Pause' }).click()
  await box().press('Escape')
  // The line counts what Resume sends, so not the one they paused.
  await page.getByText('1 message paused').waitFor()
  await say('after both')
  await log().getByText('after both', { exact: true }).waitFor()
  await page.waitForTimeout(3000)
  // Some engines forget after a Stop that the person held it.
  if (await log().getByText('mine to keep', { exact: true }).count()) console.log('✗ KNOWN, the engine: a message held back by the person was sent when the person went on')
  else {
    console.log('✓ a message held back by the person stays when the person goes on')
    // While one is held the engine starts none; taking it back lets the others go.
    await list().getByRole('listitem').filter({ hasText: 'mine to keep' }).getByRole('button', { name: 'Remove' }).click()
  }
  await log().getByText('goes on', { exact: true }).waitFor()
  await list().waitFor({ state: 'detached' })
  // First in line it is passed over by Resume, and goes with its own Send now. The answer is a slow one: this engine
  // lets the message go with the line, and the app pauses it again a moment later.
  await page.waitForTimeout(1500)
  if (await stop().count()) await stop().waitFor({ state: 'detached' })
  await say('slow with mine first')
  await stop().waitFor()
  await later('mine first'); await list().getByText('mine first').waitFor()
  await later('slow second in line'); await list().getByText('slow second in line').waitFor()
  const mine = list().getByRole('listitem').filter({ hasText: 'mine first' })
  await mine.getByRole('button', { name: 'Pause' }).click()
  await mine.getByText('Paused').waitFor({ state: 'attached' })
  await box().press('Escape')
  await page.getByText('1 message paused').waitFor()
  await page.getByRole('button', { name: 'Resume' }).and(page.getByRole('status').getByRole('button')).click()
  await log().getByText('slow second in line', { exact: true }).waitFor()
  await page.waitForTimeout(3000)
  if (await stop().count()) await stop().waitFor({ state: 'detached' })
  await page.waitForTimeout(3000)
  assert.equal(await log().getByText('mine first', { exact: true }).count(), 0, 'Resume sent what the person paused')
  assert.equal(await page.getByText('1 message paused').count(), 0, 'the line counts what the person paused')
  await mine.getByRole('button', { name: 'Send now' }).click()
  await log().getByText('mine first', { exact: true }).waitFor()
  await list().waitFor({ state: 'detached' })
  console.log('✓ Resume passes over what the person paused, and Send now sends it')
  // Quit, and stop the agents: the host stops them, the way the Browser's bar does.
  await say('slow before quitting')
  await stop().waitFor()
  await quitAndStop('kept over a quit')
  console.log('✓ quitting with "stop them" holds what waits')
  await goOn('kept over a quit')
  // The same right after a short turn, on a computer where git is slow: the engine still writes down what that turn
  // changed, and has the next message without having given it to the agent.
  await writeFile(join(home, 'slow-git'), '')
  await say('slow and then a short one')
  await stop().waitFor()
  await page.waitForTimeout(1500)
  await say('a short one')
  await log().getByText('a short one', { exact: true }).waitFor()
  await say('slow after the short one')
  await stop().waitFor()
  await quitAndStop('kept between two turns')
  console.log('✓ and between two turns')
  await rm(join(home, 'slow-git'))
  await goOn('kept between two turns')
  // Several at once: each waits in the window until the one before it has its answer, so the last ones have not left it
  // when the app quits. Resume sends those too.
  await writeFile(join(home, 'slow-git'), '')
  await say('slow and then many at once')
  await stop().waitFor()
  await page.waitForTimeout(1500)
  const many = Array.from({ length: 8 }, (_, at) => `at once ${at}`)
  for (const one of many.slice(0, -1)) await later(one)
  await quitAndStop(many.at(-1)!)
  await page.getByText('8 messages paused').waitFor()
  // The engine's have their place in its queue before them.
  const inWindow = (await list().getByRole('listitem').allInnerTexts()).filter((row) => !/^\d/.test(row)).length
  assert.ok(inWindow > 0, 'all had left the window')
  await rm(join(home, 'slow-git'))
  // The agent numbers what it answers. A row far above the screen leaves the page, so the order is that of the last ones.
  const answers = async () => Number((await log().innerText()).match(/Message \d+ of/g)?.at(-1)?.match(/\d+/)?.[0] ?? 0)
  const before = await answers()
  await goOn(many.at(-1)!)
  await log().getByText(`Message ${before + many.length} of this session.`).waitFor()
  await page.waitForTimeout(3000)
  assert.equal(await answers(), before + many.length, 'not each once')
  const last = (await log().innerText()).match(/at once \d/g) ?? []
  assert.ok(last.length > 2, 'too few to see an order')
  assert.deepEqual(last, many.slice(-last.length), 'another order')
  console.log(`✓ and ${inWindow} that had not left the window`)
  }
  // The engine restarts under a running turn with a message waiting, which nobody stopped.
  await say('slow before the restart')
  await stop().waitFor()
  await later('across a restart'); await list().getByText('across a restart').waitFor()
  const before = await enginePid()
  process.kill(before, (process.env.SIGNAL ?? 'SIGTERM') as NodeJS.Signals)
  await new Promise((done) => setTimeout(done, 15_000))
  await page.screenshot({ path: 'out/smoke/restart.png' })
  console.log(`engine ${before} → ${await enginePid()}; sent by itself: ${await log().getByText('across a restart', { exact: true }).count()}; still waiting: ${await list().getByText('across a restart').count()}; its words: ${JSON.stringify((await log().innerText()).slice(-400))}`)
} catch (error) {
  ok = false
  await mkdir('out/smoke', { recursive: true })
  await page.screenshot({ path: 'out/smoke/stop.png' })
  console.error(String(error).split('\n').slice(0, 8).join('\n'))
}
await app.close().catch(() => {})
await close(async () => {
  const pid = Number(await readFile(join(home, 'nexus', 'run', 'host.lock'), 'utf8').catch(() => ''))
  if (pid > 0) try { process.kill(pid) } catch {}
  await new Promise((done) => setTimeout(done, 1000))
})
await fake.close()
await rm(sockets, { recursive: true, force: true })
process.exit(ok ? 0 : 1)
