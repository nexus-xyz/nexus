import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync, renameSync, symlinkSync } from 'node:fs'
import { mkdir, rm, writeFile } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import { startFake } from './fake/server'
import { hashOf } from './hash'
import { launch, needScreen } from './launch'

// Agents of the person's own on the real engine (`npm run build` first): what runs on their computer is only what they
// said yes to. The built app, the real `nexus-host`, and a small program that speaks ACP (./own-program.cjs) and writes
// down each time it starts. A session's agent proposes it with the engine's own tool (`add my agent`, ./core-agent.mjs).
//   NEXUS_HOST_BINARY=<nexus-host> NEXUS_FAKE_CLAUDE=<fake-claude> npx tsx dev/core-own-agents.ts
// The engine has these agents on Linux only.

const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
const agent = resolve(process.env.NEXUS_FAKE_CLAUDE ?? join(dirname(host), 'fake-claude'))
for (const binary of [host, agent]) if (!existsSync(binary)) throw new Error(`There is no ${binary}.`)
needScreen()

const fake = await startFake()
const { app, page, home, close } = await launch(fake.at('empty'), '/', async (home) => {
  await mkdir(join(home, 'bin'))
  await writeFile(join(home, 'bin', 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${join(import.meta.dirname, 'core-agent.mjs')}' '${agent}' "$@"\n`, { mode: 0o755 })
  return { NEXUS_HOST_BINARY: host, PATH: `${join(home, 'bin')}:/usr/bin:/bin` }
})
page.setDefaultTimeout(30_000)

const project = join(home, 'bakery')
await mkdir(project)
await writeFile(join(project, 'README.md'), '# Bakery\n')
const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=T', '-c', 'user.email=t@example.com', ...args], { cwd: project, stdio: 'ignore', env: { ...process.env, HOME: home } })
git('init', '-b', 'main')
git('add', '.')
git('commit', '-m', 'First')
await app.evaluate(({ dialog }, folder) => void (dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] })), project)

interface Note {
  name: string
  pid: number
  started?: string[]
  folder?: string
  variables?: string[]
  got?: string
}
const notes = join(home, 'notes')
const noted = () => (existsSync(notes) ? readFileSync(notes, 'utf8').trim().split('\n').map((line) => JSON.parse(line) as Note) : [])
const starts = () => noted().filter(({ started }) => started)
const program = async (name: string) => {
  const path = join(home, `${name} program`)
  await writeFile(path, `#!${process.execPath}\nconst NOTES = ${JSON.stringify(notes)}\nconst NAME = ${JSON.stringify(name)}\n${readFileSync(join(import.meta.dirname, 'own-program.cjs'), 'utf8')}`, { mode: 0o755 })
  return path
}
const [good, other] = [await program('good'), await program('other')]
/** What the agent proposes: always this link, so that what is behind it can change. */
const link = join(home, 'hermes')
const pointAt = (to: string) => (symlinkSync(to, `${link}.new`), renameSync(`${link}.new`, link))
pointAt(good)
const ARGS = ['acp', '--profile', 'my work --all']
const said = join(home, 'proposed.json')

const box = page.locator('main textarea:not([inert] *)')
const say = async (text: string) => {
  await box.fill(text)
  await box.press('Enter')
}
const go = (to: string) => page.evaluate((to) => void (location.hash = to), to)
const card = page.getByRole('group', { name: 'Add “Hermes” as your own agent?' })
const yes = card.getByRole('button', { name: 'Add agent' })
/** Looks at all of it, as a person has to before the button is there. A click that was on its way adds nothing. */
const readAll = async () => {
  const rest = card.getByRole('button', { name: 'Show the rest' })
  for (let at = 0; at < 60 && !(await yes.count()); at++) {
    if (await rest.count()) await rest.click()
    await page.waitForTimeout(100)
  }
  await yes.waitFor()
  await page.waitForTimeout(1_000)
}
const until = async (what: string, check: () => unknown) => {
  for (const end = Date.now() + 30_000; !(await check()); await page.waitForTimeout(50)) assert.ok(Date.now() < end, what)
}
/** The session's agent asks for it. The same one is never asked for again once it is declined, so each has its `args`. */
const ask = async (args: string[]) => {
  await writeFile(join(home, 'proposal.json'), JSON.stringify({ version: 1, name: 'Hermes', protocol: 'acp', command: link, args }))
  await rm(said, { force: true })
  await go(session)
  await say('add my agent')
}
const propose = async (args: string[]) => {
  await ask(args)
  await card.waitFor()
}
const settings = async () => {
  await go('/settings?section=agents')
  await page.getByText('Your own agents').first().waitFor()
}
const none = async () => {
  await settings()
  await page.getByText('None yet').waitFor()
}
/** New session with the picker open on the person's own agents. */
const picker = async () => {
  await go('/')
  await page.getByRole('main').getByRole('button', { name: 'bakery' }).waitFor()
  await box.focus()
  await page.keyboard.press('Control+/')
  await page.getByPlaceholder('Search models').waitFor()
}
let session = ''
let own = ''

const steps: Record<string, () => Promise<unknown>> = {
  'a session on Claude Code, whose agent proposes the program': async () => {
    await page.getByText('What should we build?').waitFor()
    await page.getByRole('button', { name: 'Open a folder' }).click()
    await page.getByRole('main').getByRole('button', { name: 'bakery' }).waitFor()
    await say('hello')
    await page.getByText(/^Worked for/).first().waitFor({ state: 'attached' })
    session = (await hashOf(page)).replace(/^#/, '')
    await propose(['acp', 'first try'])
  },
  'the card shows the file that would run, each argument apart, and nothing has started': async () => {
    // As it opens, before anything is scrolled: the program with its whole path.
    await page.waitForTimeout(500)
    await page.screenshot({ path: 'out/own-agents-real.png' })
    const program = card.getByText(good, { exact: true }).first()
    const seen = await program.evaluate((it) => {
      const [at, box] = [it.getBoundingClientRect(), it.closest('[tabindex]')!.getBoundingClientRect()]
      return at.top >= box.top && at.bottom <= box.bottom && at.right <= box.right && it.scrollWidth <= it.clientWidth
    })
    assert.ok(seen, 'the program is not in view when the card opens')
    await readAll()
    const text = await card.innerText()
    for (const part of [good, link, 'acp', 'first try']) assert.ok(text.includes(part), `the card does not show ${part}:\n${text}`)
    assert.deepEqual(noted(), [])
  },
  'declined: the card goes, there is no such agent, and it never started': async () => {
    await card.getByRole('button', { name: 'Decline' }).click()
    await card.waitFor({ state: 'detached' })
    await none()
    assert.deepEqual(noted(), [])
  },
  'declined once, the same one is not asked for again': async () => {
    await ask(['acp', 'first try'])
    await until('the tool answered', () => existsSync(said))
    assert.match(readFileSync(said, 'utf8'), /conflict/)
    await page.waitForTimeout(1_500)
    assert.equal(await card.count(), 0)
    assert.deepEqual(noted(), [])
  },
  'the file behind it changes while the card is open: the yes is refused, and the card shows the new one': async () => {
    await propose(['acp', 'second try'])
    await readAll()
    pointAt(other)
    await yes.click()
    await card.getByText('The proposal changed').waitFor()
    await until('the card shows the other file', async () => (await card.innerText()).includes(other))
    assert.deepEqual(noted(), [])
    await card.getByRole('button', { name: 'Decline' }).click()
    await card.waitFor({ state: 'detached' })
    await none()
    assert.deepEqual(noted(), [])
    pointAt(good)
  },
  'approved: it is in Settings, and still nothing has started': async () => {
    await propose(ARGS)
    await readAll()
    await yes.click()
    await card.waitFor({ state: 'detached' })
    await settings()
    await page.getByRole('button', { name: 'Remove Hermes' }).waitFor()
    await page.waitForTimeout(1_500)
    assert.deepEqual(noted(), [])
  },
  'a session with it: it starts once, with exactly these arguments, in the folder of the project': async () => {
    await picker()
    await page.getByRole('tab', { name: /Your own agents/ }).click()
    await page.getByRole('option', { name: /Hermes/ }).click()
    await page.keyboard.press('Escape')
    await say('Sort the pictures')
    await page.getByRole('log').getByText('good got: Sort the pictures').waitFor()
    own = (await hashOf(page)).replace(/^#/, '')
    assert.notEqual(own, session)
    const [start, ...more] = starts()
    assert.equal(more.length, 0)
    assert.deepEqual([start!.name, start!.started, start!.folder], ['good', ARGS, project])
    assert.deepEqual(start!.variables!.filter((name) => /KEY|TOKEN|SECRET|CLAUDE|ANTHROPIC/.test(name)), [], 'it got a secret of ours')
    await say('And now by size')
    await page.getByRole('log').getByText('good got: And now by size').waitFor()
    assert.deepEqual(noted().flatMap(({ got }) => got ?? []), ['Sort the pictures', 'And now by size'])
  },
  'the file behind it changes after the yes: the other file still never starts': async () => {
    pointAt(other)
    await picker()
    await page.getByRole('tab', { name: /Your own agents/ }).click()
    const row = page.getByRole('option', { name: /Hermes/ })
    await row.waitFor()
    if ((await row.getAttribute('aria-disabled')) !== 'true') {
      await row.click()
      await page.keyboard.press('Escape')
      await say('Who are you')
    }
    await page.waitForTimeout(4_000)
    console.log(`  after the change it ${(await page.getByText('good got: Who are you').count()) ? 'started the approved file' : 'started nothing'}`)
    assert.deepEqual(starts().filter(({ name }) => name === 'other'), [])
    pointAt(good)
  },
  'removed while it works: it is stopped, its session stays to read, and it cannot be picked': async () => {
    await go(own)
    await page.getByRole('log').getByText('good got: And now by size').waitFor()
    await say('Work without an end')
    await page.getByRole('log').getByText('good got: Work without an end').waitFor()
    const works = noted().at(-1)!.pid
    await settings()
    await page.getByRole('button', { name: 'Remove Hermes' }).click()
    await page.getByRole('dialog').getByRole('button', { name: 'Remove' }).click()
    await page.getByText('None yet').waitFor()
    await until('the program is stopped', () => !existsSync(`/proc/${works}`))
    const before = starts().length
    await go(own)
    await page.getByRole('log').getByText('good got: And now by size').waitFor()
    await box.waitFor({ state: 'detached' })
    // Nothing says that it still works.
    await page.getByText('Esc to stop').waitFor({ state: 'detached' })
    await page.screenshot({ path: 'out/own-agents-removed.png' })
    console.log(`  after it: ${JSON.stringify((await page.getByRole('log').innerText()).slice(-300))}`)
    await picker()
    assert.equal(await page.getByRole('tab', { name: /Your own agents/ }).count(), 0)
    assert.equal(starts().length, before)
  },
}

let failed = false
await mkdir('out', { recursive: true })
for (const [name, step] of Object.entries(steps)) {
  try {
    await step()
    console.log(`✓ ${name}`)
  } catch (error) {
    failed = true
    console.error(`✗ ${name}\n${(error as Error).stack}\nIt wrote down: ${JSON.stringify(noted())}`)
    if (existsSync(said)) console.error(`The tool said: ${readFileSync(said, 'utf8')}`)
    await page.screenshot({ path: 'out/own-agents-failed.png' }).catch(() => {})
    break
  }
}
await close()
await fake.close()
process.exit(failed ? 1 : 0)
