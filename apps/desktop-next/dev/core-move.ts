import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { mkdir, readdir, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import { startFake } from './fake/server'
import { launch, needScreen } from './launch'
import { hashOf } from './hash'

// `npx tsx dev/core-move.ts` (`npm run build` first): an open session goes on with another account of its agent, on the
// real engine in a home of its own (as dev/core-check.ts, which says how to get the engine). The two accounts are two
// empty folders, and the engine's `fake-claude` plays Claude Code: no account, no login and no model is used.
// Needs an engine that moves a session (`moveSession`) and keeps it on its account (nexus #3007, #3008, #3009: a05dca41).

const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
const agent = resolve(process.env.NEXUS_FAKE_CLAUDE ?? join(dirname(host), 'fake-claude'))
for (const binary of [host, agent]) if (!existsSync(binary)) throw new Error(`There is no ${binary}. Set NEXUS_HOST_BINARY, and NEXUS_FAKE_CLAUDE when it is somewhere else.`)
needScreen()

const resets = Math.floor(Date.now() / 1000) + 2 * 3600
const fake = await startFake()
const { app, page, home, close } = await launch(fake.at('signed-out'), '/', async (home) => {
  for (const folder of ['bin', 'fake', '.claude', '.claude-work']) await mkdir(join(home, folder))
  for (const file of ['.claude.json', '.claude/.claude.json', '.claude-work/.claude.json']) await writeFile(join(home, file), '{}')
  // It says whose account it is by the folder that it was started with, and notes each start of a session.
  await writeFile(
    join(home, 'bin', 'claude'),
    `#!/bin/sh
case "$CLAUDE_CONFIG_DIR" in *-work) who=ana@personal.dev;; *) who=ana@acme.com;; esac
export FAKE_CLAUDE_DIR='${join(home, 'fake')}' FAKE_CLAUDE_INIT_ACCOUNT="{\\"email\\":\\"$who\\",\\"subscriptionType\\":\\"Claude Max\\"}" FAKE_CLAUDE_RESETS_AT=${resets}
case "$*" in *--resume*) [ -f '${join(home, 'forgets')}' ] && unset FAKE_CLAUDE_DIR;; esac
export CLAUDE_CONFIG_DIR="\${CLAUDE_CONFIG_DIR:-${join(home, '.claude')}}"
echo "$who $*" >> '${join(home, 'starts.log')}'
exec '${agent}' "$@"
`,
    { mode: 0o755 },
  )
  return { NEXUS_HOST_BINARY: host, NEXUS_API_KEY: '', PATH: `${join(home, 'bin')}:/usr/bin:/bin` }
})
const project = join(home, 'bakery')
await mkdir(project)
await writeFile(join(project, 'README.md'), '# Bakery\n')
const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=Test', '-c', 'user.email=test@example.com', ...args], { cwd: project, stdio: 'ignore', env: { ...process.env, HOME: home } })
git('init', '-b', 'main')
git('add', '.')
git('commit', '-m', 'First')
await app.evaluate(({ dialog, shell }, folder) => {
  dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] })
  shell.openExternal = () => Promise.resolve()
}, project)
page.setDefaultTimeout(30_000)

const box = page.locator('main textarea:not([inert] *)')
const log = page.getByRole('log')
const say = async (text: string) => {
  await box.fill(text)
  await box.press('Enter')
}
/** The starts that ran a conversation, oldest first. */
const starts = async () => (await readFile(join(home, 'starts.log'), 'utf8').catch(() => '')).split('\n').filter((line) => /--(resume|session-id) /.test(line))

const answers = log.getByText(/^Message \d+ of this session\./)
const answered = async (count: number) => {
  await answers.nth(count - 1).waitFor()
  assert.equal(await answers.count(), count)
}

/** Another message with nothing to do with accounts: on which one does it run? */
const runsOn = async () => (await starts()).at(-1)!.split(' ')[0]
const near = page.getByRole('switch', { name: 'Switch Claude accounts near a limit' })
/** The engine's own switch, in Settings › Agents, and what the engine then has in its file. */
const turn = async (on: boolean) => {
  const session = await hashOf(page)
  await page.evaluate(() => void (location.hash = '#/settings?section=agents'))
  await near.waitFor()
  if ((await near.getAttribute('aria-checked')) !== String(on)) await near.click()
  await page.locator(`[role=switch][aria-checked=${on}][aria-label="Switch Claude accounts near a limit"]`).waitFor()
  await page.evaluate((to) => void (location.hash = to), session)
  await log.waitFor()
  const files = (await readdir(home, { recursive: true })).filter((file) => file.endsWith('engine/settings.json'))
  assert.equal(files.length, 1, 'the engine has no settings file')
  assert.equal((JSON.parse(await readFile(join(home, files[0]!), 'utf8')) as { rotateAccounts?: boolean }).rotateAccounts, on)
}
const newSession = async (text: string) => {
  await page.evaluate(() => void (location.hash = '#/'))
  await page.getByText('What should we build?').waitFor()
  await say(text)
  await answered(1)
}
/** The account that this session goes on with from the next message, picked in the model menu. */
const pick = async (email: RegExp) => {
  await page.keyboard.press('ControlOrMeta+/')
  await page.getByRole('tab', { name: email }).click()
  await page.getByText('This session switches to this account with your next message. The conversation and files stay.').waitFor()
  // The fake agent lists no models.
  await page.getByRole('button', { name: 'Use this account' }).click()
  await page.getByText('This session switches to this account').waitFor({ state: 'detached' })
  await page.keyboard.press('Escape')
}
/** Whether every start since the first `before` ones ran on `email`, and there was one. */
const allOn = async (email: string, before: number) => {
  const since = (await starts()).slice(before)
  assert.ok(since.length > 0, 'its agent did not start')
  assert.deepEqual(since.filter((line) => !line.startsWith(`${email} `)), [], `it left ${email}`)
}
/** The account that new sessions start on, picked in Settings. */
const usual = async (email: RegExp) => {
  await page.evaluate(() => void (location.hash = '#/settings?section=agents'))
  await page.getByRole('radio', { name: email }).check({ force: true })
  await page.waitForTimeout(500)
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
/** Ends the agent of the open session, as a rest does. The next message starts it again. */
const restarts = async () => {
  await ask('stopSession', { session: (await hashOf(page)).split('/').at(-1)!, restart: true, idempotencyKey: `restart-${Date.now()}` })
  await page.waitForTimeout(1500)
}
const movedBar = page.getByText(/This session now runs on/)
/** With the switch near a limit off the session says that it waits. */
const stopped = page.getByText(/Your plan's usage limit stopped this turn\.|is used up, so this session waits\./)
const usedUp = async () => {
  await say('hitlimit')
  await stopped.waitFor()
}

const steps: Record<string, () => Promise<unknown>> = {
  'a session on the first account': async () => {
    await page.getByRole('button', { name: /without an account/i }).click()
    await page.getByRole('button', { name: 'Open a folder' }).click()
    await page.getByRole('main').getByRole('button', { name: 'bakery' }).waitFor()
    await say('hello')
    await answered(1)
  },
  // The engine's own switch is on from the start, and then it moves a session by itself near a limit.
  'the person turns the switch near a limit off': async () => {
    await turn(false)
  },
  'its plan is used up, and nothing moves by itself': async () => {
    await usedUp()
    // An account changes only before a message, so there has to be one.
    await say('still here')
    await answered(2)
    assert.ok((await starts()).every((line) => line.startsWith('ana@acme.com')), 'it moved with a message')
    await usedUp()
    await page.getByText('Or continue on your other account. The conversation and files stay.').waitFor()
    assert.equal(await page.getByRole('button', { name: 'Continue now' }).count(), 0)
    await page.waitForTimeout(2000)
    assert.ok((await starts()).every((line) => line.startsWith('ana@acme.com')), 'it moved without a press')
  },
  'one pick: the same conversation goes on, on the other account': async () => {
    await page.getByRole('button', { name: 'Pick another account' }).click()
    await page.getByRole('menuitem', { name: /ana@personal\.dev/ }).click()
    await log.getByText('Continue where you left off.').waitFor()
    await answered(3)
    assert.match((await starts()).at(-1)!, /^ana@personal\.dev /)
    await log.getByText('hello', { exact: true }).waitFor()
    // The answer comes a moment before the row that takes the bar away.
    await stopped.first().waitFor({ state: 'detached' })
    assert.equal(await movedBar.count(), 0, 'it told of the move that the person made')
  },
  'and back, from the model menu: the agent knows what was done on the other account': async () => {
    const before = (await starts()).length
    await pick(/ana@acme\.com/)
    await say('back again')
    await log.getByText("Moved to ana@acme.com's Claude plan.").waitFor()
    // The fake agent counts the messages in the conversation that it opens, with the two that the limit stopped. The
    // fifth ran on the other account: were it lost, this would be the fifth again.
    await answered(4)
    await log.getByText(/^Message 5 of this session\./).waitFor()
    await log.getByText(/^Message 6 of this session\./).waitFor()
    await allOn('ana@acme.com', before)
    // Its own file of the conversation on this account has all six.
    const files = (await readdir(join(home, '.claude'), { recursive: true })).filter((file) => file.endsWith('.jsonl'))
    assert.equal(files.length, 1)
    assert.equal((await readFile(join(home, '.claude', files[0]!), 'utf8')).trim().split('\n').length, 6)
    assert.equal(await movedBar.count(), 0)
  },
  // Claude Code cannot open its file of the conversation, so the engine starts a new one.
  'a conversation that has to start again stays on the picked account': async () => {
    await newSession('hello lost')
    const before = (await starts()).length
    await pick(/ana@personal\.dev/)
    await writeFile(join(home, 'forgets'), '')
    await say('go on')
    for (let tries = 0; tries < 100 && !(await starts()).slice(before).some((line) => line.includes('--session-id ')); tries++) await page.waitForTimeout(200)
    await rm(join(home, 'forgets'))
    const since = (await starts()).slice(before)
    assert.ok(since.some((line) => line.includes('--resume ')) && since.some((line) => line.includes('--session-id ')), 'it did not start again')
    await allOn('ana@personal.dev', before)
    // The fake agent asks first, and the card takes no press as it appears.
    await page.waitForTimeout(1500)
    await page.getByRole('button', { name: /^Allow Ctrl|^Allow$/ }).first().click()
    await page.getByRole('button', { name: 'Stop', exact: true }).waitFor({ state: 'detached' })
    await say('and now')
    await log.getByText(/^Message 2 of this session\./).last().waitFor()
    await allOn('ana@personal.dev', before)
    assert.equal(await movedBar.count(), 0)
  },
  'a session that goes back to before its first message stays on the picked account': async () => {
    await newSession('hello rewound')
    const before = (await starts()).length
    await pick(/ana@personal\.dev/)
    await say('go on')
    await answered(2)
    await page.getByRole('button', { name: 'Stop', exact: true }).waitFor({ state: 'detached' })
    await log.getByText('hello rewound', { exact: true }).hover()
    await page.getByRole('button', { name: 'Rewind to here' }).first().click()
    await page.getByRole('dialog').getByRole('button', { name: 'Rewind' }).click()
    await log.getByText('hello rewound', { exact: true }).waitFor({ state: 'detached' })
    for (let tries = 0; tries < 100 && (await box.inputValue()) !== 'hello rewound'; tries++) await page.waitForTimeout(100)
    await say('hello instead')
    await answered(1)
    assert.match((await starts()).at(-1)!, /--session-id /, 'it did not begin a new conversation')
    await allOn('ana@personal.dev', before)
    assert.equal(await movedBar.count(), 0)
  },
  'with the switch off, a used up session stays, also when new sessions start on another account': async () => {
    await newSession('hello usual')
    assert.equal(await runsOn(), 'ana@acme.com')
    await usedUp()
    const session = await hashOf(page)
    await usual(/ana@personal\.dev/)
    await page.evaluate((to) => void (location.hash = to), session)
    await page.getByText(/ana@acme\.com is used up, so this session waits/).waitFor()
    // Its agent starts again, as it does after a rest: only a start can change the account.
    const before = (await starts()).length
    await restarts()
    await say('go on')
    await answered(2)
    await allOn('ana@acme.com', before)
    assert.equal(await log.getByText(/^(Moved to|Running on) /).count(), 0)
    assert.equal(await movedBar.count(), 0)
    await usual(/ana@acme\.com/)
  },
  'with the switch off, a session whose account is gone starts on no other': async () => {
    await usual(/ana@personal\.dev/)
    await newSession('hello gone')
    assert.equal(await runsOn(), 'ana@personal.dev')
    await usual(/ana@acme\.com/)
    await page.goBack()
    await log.getByText('hello gone', { exact: true }).waitFor()
    const before = (await starts()).length
    await restarts()
    await rename(join(home, '.claude-work'), join(home, 'claude-work-gone'))
    await say('go on')
    await log.getByText(/The Claude account of this session is no longer on this computer\. Pick another account/).waitFor()
    await page.waitForTimeout(1000)
    const since = (await starts()).slice(before)
    await rename(join(home, 'claude-work-gone'), join(home, '.claude-work'))
    assert.deepEqual(since, [], 'another account took the turn')
    assert.equal(await movedBar.count(), 0)
  },
  'with the switch on, a session that is used up moves by itself with its next message, and says so': async () => {
    await newSession('hello two')
    assert.equal(await runsOn(), 'ana@acme.com')
    await usedUp()
    await turn(true)
    await say('go on')
    await answered(2)
    assert.equal(await runsOn(), 'ana@personal.dev')
    // The session's own line says it, so no bar does.
    assert.equal(await movedBar.filter({ visible: true }).count(), 0)
    await log.getByText(/Running on ana@personal\.dev's Claude plan: ana@acme\.com has used 100%/).waitFor()
  },
  // The switch is on, and new sessions start on ana@acme.com. This one names the other account.
  'a start on a picked account runs there, stays there when it is used up, and leaves new sessions as they were': async () => {
    await page.evaluate(() => void (location.hash = '#/'))
    await page.getByText('What should we build?').waitFor()
    await page.keyboard.press('ControlOrMeta+/')
    await page.getByRole('tab', { name: /ana@personal\.dev/ }).click()
    await page.getByRole('button', { name: 'Use this account' }).click()
    await page.keyboard.press('Escape')
    await say('hello named')
    await answered(1)
    assert.equal(await runsOn(), 'ana@personal.dev')
    await usedUp()
    await page.getByText(/^ana@personal\.dev is used up, so this session waits/).waitFor()
    const before = (await starts()).length
    // Not for a moment either. The page of the session before is kept, out of sight, with a bar of its own.
    const told: string[] = []
    const looks = setInterval(() => void movedBar.filter({ visible: true }).allTextContents().then((all) => told.push(...all), () => {}), 50)
    await say('go on')
    await answered(2)
    await page.waitForTimeout(1000)
    clearInterval(looks)
    assert.ok((await starts()).slice(before).every((line) => line.startsWith('ana@personal.dev')), 'it left the picked account')
    assert.equal(await runsOn(), 'ana@personal.dev')
    assert.deepEqual(told, [])
    await page.evaluate(() => void (location.hash = '#/settings?section=agents'))
    assert.ok(await page.getByRole('radio', { name: /ana@acme\.com/ }).isChecked(), 'new sessions start on another account now')
  },
}

let failed = false
for (const [name, step] of Object.entries(steps)) {
  try {
    await step()
    console.log(`✓ ${name}`)
  } catch (error) {
    failed = true
    console.error(`✗ ${name}\n${String(error).split('\n').slice(0, 6).join('\n')}`)
    await mkdir('out/smoke', { recursive: true })
    await page.screenshot({ path: 'out/smoke/move.png' })
    console.error((await starts()).map((line) => line.slice(0, 160)).join('\n'))
    break
  }
}
await close(async () => {
  // The engine of this home alone.
  const pid = Number(await readFile(join(home, 'nexus', 'run', 'host.lock'), 'utf8').catch(() => '0'))
  if (pid > 0) process.kill(pid)
  await new Promise((done) => setTimeout(done, 800))
})
await fake.close()
process.exit(failed ? 1 : 0)
