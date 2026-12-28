import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { loadavg } from 'node:os'
import { dirname, join } from 'node:path'
import { startFake } from './fake/server'
import { launch, needScreen } from './launch'
import { keepSlow } from './slow'
import { hashOf } from './hash'

// A day of work in one session on a real engine: it opens at its end, scrolls, finds and streams, and leaving and
// coming back does not add to memory. `npm run build`, then
//   NEXUS_HOST_BINARY=<nexus-host> NEXUS_FAKE_CLAUDE=<fake-claude> npx tsx dev/core-long.ts [turns] [steps in each] [open]
// `open`: only how long it takes to open it and to come back to it, for a very long one.
// No model and no account is used. The numbers go to out/long.json.

const turns = Number(process.argv[2] ?? 30)
const steps = Number(process.argv[3] ?? 50)
const host = process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host'
const agent = process.env.NEXUS_FAKE_CLAUDE ?? join(dirname(host), 'fake-claude')
needScreen()
const fake = await startFake()
const { app, page, home, close } = await launch(fake.at('empty'), '/', async (home) => {
  await mkdir(join(home, 'bin'))
  await writeFile(join(home, 'bin', 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${join(import.meta.dirname, 'core-agent.mjs')}' '${agent}' "$@"\n`, { mode: 0o755 })
  return { NEXUS_HOST_BINARY: host, PATH: `${join(home, 'bin')}:/usr/bin:/bin` }
})
const project = join(home, 'bakery')
await mkdir(project, { recursive: true })
await writeFile(join(project, 'README.md'), '# Bakery\n')
const git = (...a: string[]) => execFileSync('git', ['-c', 'user.name=T', '-c', 'user.email=t@example.com', ...a], { cwd: project, stdio: 'ignore', env: { ...process.env, HOME: home } })
git('init', '-b', 'main')
git('add', '.')
git('commit', '-m', 'First')
await app.evaluate(({ dialog }, folder) => {
  dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] })
}, project)

page.setDefaultTimeout(180_000)
const traces = await keepSlow(app, page, 'core-long')
const errors: string[] = []
page.on('pageerror', (error) => errors.push(error.message))
const box = page.locator('main textarea[data-composer]:not([inert] *)')
const log = page.getByRole('log')
const stop = page.getByRole('button', { name: 'Stop', exact: true })
const result: Record<string, unknown> = { turns, steps, load: loadavg()[0] }
const note = (name: string, value: unknown) => {
  result[name] = value
  console.log(name, JSON.stringify(value))
}
const timed = async (act: () => Promise<unknown>) => {
  const from = performance.now()
  await act()
  return Math.round(performance.now() - from)
}
const cdp = await app.context().newCDPSession(page)
await cdp.send('Performance.enable')
const used = async () => {
  for (let i = 0; i < 2; i++) {
    await cdp.send('HeapProfiler.collectGarbage')
    await page.waitForTimeout(300)
  }
  const { metrics } = await cdp.send('Performance.getMetrics')
  const of = (name: string) => metrics.find((one) => one.name === name)?.value ?? 0
  return { heapMb: Math.round(of('JSHeapUsedSize') / 1e5) / 10, nodes: of('Nodes'), listeners: of('JSEventListeners') }
}
/** How far the transcript is from its end, in px. */
const fromEnd = () => log.evaluate((view) => Math.round(view.scrollHeight - view.clientHeight - view.scrollTop))
/** Tasks that held the page for 50 ms or more, since the last call. */
const watchTasks = () =>
  page.evaluate(() => {
    const seen: number[] = []
    Object.assign(window, { seenTasks: seen })
    new PerformanceObserver((list) => seen.push(...list.getEntries().map((entry) => entry.duration))).observe({ type: 'longtask' })
  })
const tasks = () =>
  page.evaluate(() => {
    const seen = (window as unknown as { seenTasks: number[] }).seenTasks.splice(0)
    return { count: seen.length, worstMs: Math.round(Math.max(0, ...seen)), totalMs: Math.round(seen.reduce((a, b) => a + b, 0)) }
  })

await page.getByText('What should we build?').waitFor()
await page.getByRole('button', { name: 'Open a folder' }).click()
await page.getByRole('main').getByRole('button', { name: 'bakery' }).waitFor()
const send = async (words: string) => {
  await box.fill(words)
  await box.press('Enter')
  // What shows the turn came: its own words, or after a long one the last step, since they are far up by then.
  const shift = /long shift (\d+) of (\d+)/.exec(words)
  await (shift ? log.getByText(`marker-${shift[1]}-${shift[2]}`) : log.getByText(words, { exact: true })).last().waitFor()
  await stop.waitFor({ state: 'detached' })
}
note('writingMs', await timed(async () => {
  for (let turn = 1; turn <= turns; turn++) await send(`long shift ${turn} of ${steps}`)
}))
await log.getByText(`marker-${turns}-${steps}`).waitFor()
const session = await hashOf(page)
note('atEndAfterWriting', await fromEnd())

// Opened again, as after a restart: every event comes from the engine.
note('reopenMs', await timed(async () => {
  await page.reload()
  await log.getByText(`marker-${turns}-${steps}`).waitFor()
}))
await page.evaluate('globalThis.__name = (value) => value')
await page.waitForTimeout(1500)
note('atEndAfterReopen', await fromEnd())
// From another view, as a person does: first with nothing of it here, then again and again while it is kept.
/** From the change of address to the frame that shows the last answer. */
const shows = (hash: string, words: string) =>
  page.evaluate(
    async ([hash, words]) => {
      const from = performance.now()
      location.hash = hash
      while (!Array.from(document.querySelectorAll('[role=log]')).some((view) => !view.closest('[inert]') && view.textContent.includes(words))) await new Promise(requestAnimationFrame)
      // After the frame is drawn.
      await new Promise((drawn) => {
        const next = new MessageChannel()
        next.port1.onmessage = drawn
        next.port2.postMessage(0)
      })
      return Math.round(performance.now() - from)
    },
    [hash, words] as const,
  )
await page.evaluate(() => void (location.hash = '/'))
await page.reload()
await page.getByText('What should we build?').waitFor()
await page.evaluate('globalThis.__name = (value) => value')
await page.waitForTimeout(1500)
note('openMs', await shows(session, `marker-${turns}-${steps}`))
const backMs: number[] = []
for (let i = 0; i < 5; i++) {
  await page.waitForTimeout(i === 0 ? 4_000 : 500)
  await page.evaluate(() => void (location.hash = '/'))
  await page.getByText('What should we build?').waitFor()
  await page.waitForTimeout(500)
  backMs.push(await shows(session, `marker-${turns}-${steps}`))
}
note('backMs', backMs)
async function end() {
  await close(async () => {
    const pid = Number(await readFile(join(home, 'nexus', 'run', 'host.lock'), 'utf8').catch(() => ''))
    if (pid > 0) process.kill(pid)
    await new Promise((done) => setTimeout(done, 1000))
  })
  await fake.close()
}
if (process.argv[4] === 'open') {
  note('open', await used())
  note('slow', await traces.done())
  note('errors', [...new Set(errors)])
  await end()
  process.exit(errors.length ? 1 : 0)
}
await watchTasks()
note('open', await used())

await log.hover()
note('wheelUpMs', await timed(async () => {
  for (let i = 0; i < 60; i++) {
    await page.mouse.wheel(0, -900)
    await page.waitForTimeout(16)
  }
}))
note('wheelTasks', await tasks())
// What the person reads stays where it is.
const top = () => log.evaluate((view) => Math.round(view.scrollTop))
const before = await top()
await page.waitForTimeout(1000)
note('movedWhileReading', (await top()) - before)

// The first words of the day.
await page.keyboard.press('Control+f')
const find = page.getByRole('textbox', { name: 'Find in this session' }).or(page.getByRole('searchbox', { name: 'Find in this session' }))
note('findFirstMs', await timed(async () => {
  await page.getByRole('button', { name: 'Whole word' }).click()
  await find.fill('marker-1-1')
  await find.press('Enter')
  await log.getByText(/marker-1-1(?!\d)/).first().waitFor()
}))
note('findTasks', await tasks())
await mkdir('out', { recursive: true })
await page.screenshot({ path: 'out/long-find.png' })
await find.press('Escape')
await find.waitFor({ state: 'detached' })

// Typing and a new turn, at the end of all that.
await box.click()
note('typeMs', await timed(() => box.pressSequentially('typing at the end of a long day', { delay: 0 })))
note('typeTasks', await tasks())
await box.fill('')
/** Seconds the page's thread spent, so far: less moved by a busy machine than the clock is. */
const spent = async () => {
  const { metrics } = await cdp.send('Performance.getMetrics')
  return Object.fromEntries(['TaskDuration', 'ScriptDuration', 'LayoutDuration', 'RecalcStyleDuration'].map((name) => [name.replace('Duration', 'Ms'), Math.round((metrics.find((one) => one.name === name)?.value ?? 0) * 1000)]))
}
const earlier = await spent()
note('turnMs', await timed(() => send('long shift 999 of 100')))
note('turnCpu', Object.fromEntries(Object.entries(await spent()).map(([name, ms]) => [name, ms - earlier[name]!])))
await log.getByText('marker-999-100').waitFor()
note('atEndAfterTurn', await fromEnd())
note('turnTasks', await tasks())
await page.screenshot({ path: 'out/long-end.png' })

// Away and back, again and again. Five short sessions push it out of the ones that stay live.
const others: string[] = []
for (let i = 1; i <= 5; i++) {
  await page.evaluate(() => void (location.hash = '/'))
  await page.getByText('What should we build?').waitFor()
  await send(`short session ${i}`)
  others.push(await hashOf(page))
}
const rounds: Awaited<ReturnType<typeof used>>[] = []
for (let round = 0; round < 8; round++) {
  for (const [at, other] of others.entries()) {
    await page.evaluate((hash) => void (location.hash = hash), other)
    await log.getByText(`short session ${at + 1}`, { exact: true }).waitFor()
  }
  await page.waitForTimeout(1500)
  await page.evaluate((hash) => void (location.hash = hash), session)
  await log.getByText('marker-999-100').waitFor()
  rounds.push(await used())
  console.log('  round', round, JSON.stringify(rounds.at(-1)))
}
note('rounds', rounds)
note('slow', await traces.done())
note('errors', [...new Set(errors)])
await writeFile('out/long.json', JSON.stringify(result, null, 2))
await end()
assert.deepEqual(errors, [])
assert.deepEqual([result.atEndAfterWriting, result.atEndAfterReopen, result.atEndAfterTurn, result.movedWhileReading], [0, 0, 0, 0], 'it opens and stays at the end, and what is read does not move')
assert.ok(rounds.at(-1)!.heapMb - rounds[1]!.heapMb < 3 && rounds.at(-1)!.listeners <= rounds[1]!.listeners, 'leaving and coming back adds nothing')
process.exit(0)
