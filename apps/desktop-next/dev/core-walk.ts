import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { startFake } from './fake/server'
import { launch, needScreen } from './launch'

// A walk through a conversation on a real engine: attachments, mentions, commands, find, copy, a long message, a failed
// turn, the plan's limit and a waiting message changed while the agent works. `npm run build`, then
//   NEXUS_HOST_BINARY=<nexus-host> NEXUS_FAKE_CLAUDE=<fake-claude> npx tsx dev/core-walk.ts [word in a step's name]
// Each step says what it saw and leaves a picture in out/walk. No model and no account is used.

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
await mkdir(join(project, 'src'), { recursive: true })
await writeFile(join(project, 'README.md'), '# Bakery\n')
await writeFile(join(project, 'src', 'oven.ts'), 'export const heat = 220\n')
const git = (...a: string[]) => execFileSync('git', ['-c', 'user.name=T', '-c', 'user.email=t@example.com', ...a], { cwd: project, stdio: 'ignore', env: { ...process.env, HOME: home } })
git('init', '-b', 'main')
git('add', '.')
git('commit', '-m', 'First')
await app.evaluate(({ dialog }, folder) => {
  dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] })
}, project)

page.setDefaultTimeout(45_000)
const errors: string[] = []
page.on('pageerror', (error) => errors.push(error.message))
const box = page.locator('main textarea[data-composer]:not([inert] *)')
const say = async (text: string) => {
  await box.fill(text)
  await box.press('Enter')
}
const log = page.getByRole('log')
const stop = page.getByRole('button', { name: 'Stop', exact: true })
const idle = () => stop.waitFor({ state: 'detached' })
const until = async (check: () => Promise<boolean>) => {
  for (let tries = 0; !(await check()); tries++) {
    assert.ok(tries < 300, 'it never came to be')
    await new Promise((done) => setTimeout(done, 100))
  }
}
/** What was copied, once it is what it should be: the copy takes a moment on a slow computer. */
const copied = async (wanted: string | RegExp) => {
  let is = ''
  for (let tries = 0; tries < 50; tries++) {
    is = await app.evaluate(({ clipboard }) => clipboard.readText())
    if (typeof wanted === 'string' ? is === wanted : wanted.test(is)) return
    await new Promise((done) => setTimeout(done, 100))
  }
  typeof wanted === 'string' ? assert.equal(is, wanted) : assert.match(is, wanted)
}
const shot = async (name: string) => {
  await mkdir('out/walk', { recursive: true })
  await page.screenshot({ path: `out/walk/${name}.png` })
}
const newSession = async (first: string) => {
  await page.evaluate(() => void (location.hash = '/'))
  await page.getByText('What should we build?').waitFor()
  await say(first)
  await page.getByRole('log').getByText(first, { exact: true }).first().waitFor()
  await page.getByText(/^(Worked for|Failed|Done|Stopped)/).last().waitFor()
}

await page.getByText('What should we build?').waitFor()
await page.getByRole('button', { name: 'Open a folder' }).click()
await page.getByRole('main').getByRole('button', { name: 'bakery' }).waitFor()
await newSession('hello oven')

const steps: Record<string, () => Promise<unknown>> = {
  'attachments: a picture and a data file go with a message and are there after a reload': async () => {
    const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64')
    await page.locator('main input[type=file]').setInputFiles([
      { name: 'crumb.png', mimeType: 'image/png', buffer: png },
      { name: 'flour.csv', mimeType: 'text/csv', buffer: Buffer.from('kind,kg\nrye,3\n') },
    ])
    await page.getByRole('list', { name: 'Attached files' }).getByText('flour.csv').waitFor()
    await say('look at these')
    await idle()
    await page.getByRole('list', { name: 'Attached files' }).waitFor({ state: 'detached' })
    await log.getByText('flour.csv').first().waitFor()
    await shot('attachments')
    await page.reload()
    await log.getByText('flour.csv').first().waitFor()
    await log.getByText('crumb.png').first().or(log.locator('img').last()).first().waitFor()
    assert.equal(await log.getByText('Attached files (on this session').count(), 0, 'the engine’s note about the files shows')
    await shot('attachments-after-reload')
  },
  'mentions: @ finds a file of the project': async () => {
    await box.fill('read @oven')
    await page.getByRole('option', { name: /oven\.ts/ }).waitFor()
    await shot('mention')
    await box.press('Enter')
    assert.match(await box.inputValue(), /^read @src\/oven\.ts $/)
    await box.press('Enter')
    await log.getByText('src/oven.ts').first().waitFor()
    await idle()
  },
  'commands: / lists the agent’s own, and one of them is sent': async () => {
    await box.fill('/')
    await page.getByRole('option', { name: /\/compact/ }).waitFor()
    await page.getByRole('option', { name: /\/review/ }).waitFor()
    await shot('commands')
    await box.fill('/rev')
    await box.press('Enter')
    assert.equal((await box.inputValue()).trim(), '/review')
    await box.press('Enter')
    await log.getByText('/review', { exact: true }).waitFor()
    await idle()
  },
  'find: finds in the session, counts and steps': async () => {
    await page.keyboard.press('Control+f')
    const find = page.getByRole('textbox', { name: 'Find in this session' }).or(page.getByRole('searchbox', { name: 'Find in this session' }))
    await find.fill('oven')
    await page.getByText(/^\d+ of \d+$|^\d+\/\d+$/).waitFor()
    await shot('find')
    await find.press('Enter')
    await page.keyboard.press('Escape')
    await find.waitFor({ state: 'detached' })
  },
  'copy: a message and an answer': async () => {
    // The second copy was missed once, and never in 170 tries since: what was pressed and written is told.
    await page.evaluate(`(() => {
      const seen = (window.seen = [])
      for (const kind of ['pointerdown', 'pointerup', 'click', 'scroll']) window.addEventListener(kind, ({ target }) => seen.push(kind + ' ' + (target.closest?.('button')?.getAttribute('aria-label') ?? target.nodeName)), true)
      const write = navigator.clipboard.writeText.bind(navigator.clipboard)
      navigator.clipboard.writeText = (text) => (seen.push('writes ' + text.slice(0, 40)), write(text).then(() => void seen.push('written'), (error) => (seen.push(String(error)), Promise.reject(error))))
    })()`)
    const missed = async (error: Error) => {
      throw new Error(`${error.message}\nseen: ${JSON.stringify(await page.evaluate('window.seen'))}`)
    }
    await log.getByText('hello oven', { exact: true }).hover()
    await page.getByRole('button', { name: 'Copy message' }).first().click()
    await copied('hello oven')
    await page.getByRole('button', { name: 'Copy answer' }).last().click()
    await copied(/Message \d+ of this session/).catch(missed)
  },
  'a very long message folds and copies whole': async () => {
    const long = Array.from({ length: 400 }, (_, at) => `line ${at} of a long note about flour`).join('\n')
    await box.fill(long)
    await box.press('Enter')
    await idle()
    await log.getByText('line 0 of a long note', { exact: false }).waitFor()
    const all = page.getByRole('button', { name: 'Show all' })
    await all.waitFor()
    assert.ok((await log.getByText('line 0 of a long note', { exact: false }).boundingBox())!.height < 9000)
    await shot('long-message')
    await all.click()
    await page.getByRole('button', { name: 'Show less' }).click()
    await log.getByText('line 0 of a long note', { exact: false }).hover()
    await page.getByRole('button', { name: 'Copy message' }).last().click()
    await copied(long)
  },
  'a waiting message is changed while the agent works, and goes with the new words': async () => {
    await say('slow')
    await stop.waitFor()
    await box.fill('buy rye')
    await box.press('Control+Enter')
    const list = page.getByRole('list', { name: 'Queued messages' })
    await list.getByRole('button', { name: 'Edit' }).click()
    const field = page.getByRole('textbox', { name: 'Edit the queued message' })
    await field.fill('buy wheat')
    await field.press('Enter')
    await list.getByText('buy wheat').waitFor()
    await shot('queue-edit')
    await box.press('Escape')
    await page.getByText('1 message paused').waitFor()
    await page.getByRole('button', { name: 'Resume' }).click()
    await log.getByText('buy wheat', { exact: true }).waitFor()
    await list.waitFor({ state: 'detached' })
    assert.equal(await log.getByText('buy rye', { exact: true }).count(), 0)
    await idle()
  },
  'the effort is changed midway: the next turn goes, and the session keeps it': async () => {
    const bar = page.locator('main [data-bottom-bar]').last()
    const read = async () => (await bar.innerText()).replace(/\s+/g, ' ')
    await bar.getByRole('button', { name: /^Model:/ }).click()
    await shot('models')
    // This engine offers one model only, so the effort is what changes here.
    await page.getByRole('radiogroup', { name: 'Effort' }).getByRole('radio', { name: 'High', exact: true }).click()
    await page.keyboard.press('Escape')
    await until(async () => (await read()).includes('High'))
    await say('with more effort')
    await idle()
    await page.getByText(/^Worked for/).last().waitFor()
    await page.reload()
    await page.getByText(/^Worked for/).last().waitFor()
    await until(async () => (await read()).includes('High'))
  },
  'a failed turn says why, and the person goes on': async () => {
    await say('crash')
    await page.getByText(/^Failed/).last().waitFor()
    await shot('failed')
    await say('are you there')
    await page.getByText(/^Worked for/).last().waitFor()
    await idle()
  },
  'the plan’s limit says when it resets and what can be done': async () => {
    await newSession('start over')
    await say('hitlimit')
    await idle()
    await page.getByRole('status').filter({ hasText: /plan used up/i }).waitFor()
    await shot('limit')
    console.log('  the bar says:', (await page.getByRole('status').filter({ hasText: /plan used up/i }).innerText()).replace(/\s+/g, ' '))
  },
}

const asked = process.argv.slice(2).join(' ')
let ok = true
for (const [step, act] of Object.entries(steps).filter(([name]) => name.includes(asked))) {
  try {
    await act()
    console.log(`✓ ${step}`)
  } catch (error) {
    ok = false
    console.error(`✗ ${step}\n${String(error).split('\n').slice(0, 5).join('\n')}`)
    await shot(`failed-${step.split(':')[0]!.replace(/\W+/g, '-')}`)
    await page.keyboard.press('Escape')
    await box.fill('').catch(() => {})
  }
}
if (errors.length) console.error(`page errors:\n${[...new Set(errors)].join('\n')}`)
await close(async () => {
  const pid = Number(await readFile(join(home, 'nexus', 'run', 'host.lock'), 'utf8').catch(() => ''))
  if (pid > 0) process.kill(pid)
  await new Promise((done) => setTimeout(done, 1000))
})
await fake.close()
process.exit(ok ? 0 : 1)
