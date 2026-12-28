import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import { startFake } from './fake/server'
import electron from 'electron'
import { _electron } from 'playwright-core'
import { launch, needScreen } from './launch'

// `npm run none:check` (`npm run build` first): the app for somebody without a Nexus account, against the real engine in
// a home of its own (as dev/core-check.ts, which says how to get the engine). From a fresh start to an answer, by
// pointer and by keyboard; then an account later, out again, and a sign-in that ended by itself.

const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
const agent = resolve(process.env.NEXUS_FAKE_CLAUDE ?? join(dirname(host), 'fake-claude'))
for (const binary of [host, agent]) if (!existsSync(binary)) throw new Error(`There is no ${binary}. Set NEXUS_HOST_BINARY, and NEXUS_FAKE_CLAUDE when it is somewhere else.`)
needScreen()

const fake = await startFake()
const base = fake.at('signed-out')
const { app, page, home, env, close } = await launch(base, '/', async (home) => {
  // As on the first day: the first run is still to come.
  await writeFile(join(home, 'electron', 'desktop.json'), JSON.stringify({ shortcut: null, keepAgents: true, onboarding: null }))
  await mkdir(join(home, 'bin'))
  const words = join(import.meta.dirname, 'core-agent.mjs')
  await writeFile(join(home, 'bin', 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${words}' '${agent}' "$@"\n`, { mode: 0o755 })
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
  // Nobody's browser opens.
  shell.openExternal = () => Promise.resolve()
}, project)
page.setDefaultTimeout(30_000)

const enginePid = async () => Number(await readFile(join(home, 'nexus', 'run', 'host.lock'), 'utf8').catch(() => '0'))
const list = page.getByRole('navigation', { name: 'Sessions' })
const box = page.locator('main textarea:not([inert] *)')
const log = page.getByRole('log')
const worked = () => log.getByText(/^Worked for/).last().waitFor({ timeout: 45_000 })
const row = (text: string) => list.getByText(text).first()
/** The rail beside the list. */
const rail = page.getByRole('navigation', { name: 'Main' })
const signIn = rail.getByRole('button', { name: 'Sign in', exact: true })
const person = rail.getByRole('button', { name: /^Sam Example/ })
/** The app opens without an account: by the button of the sign-in page. */
const goOn = async () => {
  const button = page.getByRole('button', { name: /without an account/i })
  if (await button.count()) await button.click()
  else await page.evaluate(() => (window as unknown as { nexus: { call(method: string): Promise<unknown> } }).nexus.call('auth.continueWithout'))
}
const state = () => page.evaluate(() => (window as unknown as { nexus: { call(method: string): Promise<{ auth: { status: string; none?: boolean; expired?: boolean } }> } }).nexus.call('host.state')).then(({ auth }) => auth)
const picture = (name: string) => page.screenshot({ path: `out/smoke/none-${name}.png` })
/** The start is known: which agent runs, and where. */
const ready = () => page.locator('main').getByRole('button', { name: /Claude|Opus|Sonnet|Default/ }).first().waitFor()

/** Starts the app again in the same home, looks at it, and closes it. */
async function again(look: (page: typeof first) => Promise<unknown>) {
  const next = await _electron.launch({ executablePath: electron as unknown as string, args: ['.'], env, timeout: 20_000 })
  try {
    // Nobody's browser opens here either: one that does keeps this app from ending.
    await next.evaluate(({ shell }) => void (shell.openExternal = () => Promise.resolve()))
    const page = await next.firstWindow()
    page.setDefaultTimeout(20_000)
    await page.locator('html[data-ready]').waitFor()
    await look(page)
  } finally {
    await next.close()
  }
}
const first = page

const steps: Record<string, () => Promise<unknown>> = {
  'the first run without an account, by keyboard, and one quiet place that says so': async () => {
    await page.getByRole('heading', { name: /Nexus/ }).waitFor()
    fake.asked()
    await goOn()
    // The first run: no GitHub without an account, so the folder comes right after the subscriptions.
    await page.getByRole('heading', { name: 'Connect your subscriptions' }).waitFor()
    await page.getByRole('list', { name: 'Your subscriptions' }).getByText('Claude', { exact: true }).waitFor()
    await picture('plans')
    await page.keyboard.press('Enter')
    await page.getByRole('heading', { name: 'Choose a project' }).waitFor()
    await page.getByRole('button', { name: 'Open folder…' }).and(page.locator(':enabled')).waitFor()
    await picture('start')
    await page.keyboard.press('Enter')
    await page.getByText('What should we build?').waitFor()
    await signIn.waitFor()
    assert.equal(await page.getByRole('dialog').count(), 0)
    await page.waitForFunction(() => !document.querySelector('main .animate-spin'), undefined, { timeout: 20_000 })
    await picture('fresh')
  },
  'by pointer: a message in that folder, and its answer': async () => {
    await page.getByRole('main').getByRole('button', { name: 'bakery' }).waitFor()
    await ready()
    await box.click()
    await page.keyboard.type('hello from the pointer')
    await page.getByRole('button', { name: /^Send/ }).click()
    await worked()
    await picture('answered')
  },
  'by keyboard: a new session, a message and its answer': async () => {
    await page.keyboard.press('Control+n')
    await page.getByText('What should we build?').waitFor()
    await ready()
    await page.waitForFunction(() => document.activeElement?.matches('main textarea'))
    await page.keyboard.type('hello from the keyboard')
    await page.keyboard.press('Enter')
    await log.getByText('hello from the keyboard').waitFor()
    await worked()
  },
  'the cloud, reached for by keyboard: one card, and Escape goes back to the words': async () => {
    await page.keyboard.press('Control+n')
    await ready()
    await box.fill('still here')
    const place = page.locator('main').getByRole('button', { name: /^(Local|Worktree)$/ })
    await place.focus()
    await page.keyboard.press('Enter')
    await page.getByRole('menuitemcheckbox', { name: /^Cloud/ }).waitFor()
    await page.keyboard.type('Cloud')
    // The mark moves a moment after the key.
    await page.locator('[role="menuitemcheckbox"][data-highlighted]', { hasText: 'Cloud' }).waitFor()
    await page.keyboard.press('Enter')
    const card = page.getByRole('region', { name: 'Sign up to use cloud' })
    await card.waitFor()
    await page.waitForFunction(() => document.activeElement?.textContent === 'Sign up')
    await picture('cloud')
    await page.keyboard.press('Escape')
    await card.waitFor({ state: 'detached' })
    await page.waitForFunction(() => document.activeElement?.matches('main textarea'))
    assert.equal(await box.inputValue(), 'still here')
    await place.waitFor()
  },
  'every tab of the sidebar and every page of the settings opens': async () => {
    for (const tab of ['Channels', 'Artifacts', 'Work']) {
      await page.getByRole('tab', { name: tab }).click()
      await page.waitForTimeout(300)
    }
    await page.keyboard.press('Control+,')
    const settings = page.getByRole('navigation', { name: 'Settings' })
    await settings.waitFor()
    const pages = settings.getByRole('button')
    for (let at = 0; at < (await pages.count()); at++) {
      await pages.nth(at).click({ timeout: 5_000 })
      await page.waitForTimeout(200)
    }
    await page.keyboard.press('Control+n')
    await ready()
  },
  'nothing was asked of Gateway but notices for this build': async () => {
    assert.deepEqual([...new Set(fake.asked())].filter((path) => path !== '/v1/client-notices'), [])
  },
  'a sign-in from the card keeps the sessions, the project and the words': async () => {
    await signIn.click()
    const card = page.getByRole('region', { name: 'You use Nexus without an account' })
    await card.getByRole('button', { name: 'Sign in' }).click()
    await page.getByText('KBDT-4821').waitFor()
    await person.waitFor()
    await row('hello from the pointer').waitFor()
    await row('hello from the keyboard').waitFor()
    await page.getByText('What should we build?').waitFor()
    await page.waitForFunction(() => document.querySelector<HTMLTextAreaElement>('main textarea')?.value === 'still here')
    await picture('signed-in')
  },
  'one of the account, on this computer': async () => {
    await ready()
    await box.fill('only with the account')
    await box.press('Enter')
    await worked()
    await row('only with the account').waitFor()
  },
  'signed out and without an account: the engine stays, and nothing of the account shows': async () => {
    const before = await enginePid()
    await person.click()
    await page.getByRole('menuitem', { name: 'Sign out' }).click()
    await page.getByRole('heading', { name: /Nexus/ }).waitFor()
    assert.equal(await page.getByText('hello from the pointer').count(), 0)
    await goOn()
    await signIn.waitFor()
    await row('hello from the pointer').waitFor()
    await page.waitForTimeout(1_500)
    assert.equal(await list.getByText('only with the account').count(), 0, 'a session of the account shows without it')
    assert.equal(await enginePid(), before)
    await picture('out-again')
  },
  'started again, it opens without an account at once': async () => {
    await app.close()
    await again(async (page) => {
      await page.getByText('What should we build?').waitFor()
      const list = page.getByRole('navigation', { name: 'Sessions' })
      await list.getByText('hello from the pointer').first().waitFor()
      const rail = page.getByRole('navigation', { name: 'Main' })
      await rail.getByRole('button', { name: 'Sign in', exact: true }).click()
      await page.getByRole('region', { name: 'You use Nexus without an account' }).getByRole('button', { name: 'Sign in' }).click()
      await rail.getByRole('button', { name: /^Sam Example/ }).waitFor()
    })
  },
  'a sign-in that ended by itself waits for a new one, and shows no session': async () => {
    // Gateway forgets it, as when it is revoked elsewhere.
    await fetch(`${base}/v1/auth/logout`, { method: 'POST', body: '{}' })
    await again(async (page) => {
      await page.getByRole('heading', { name: 'Your sign-in expired' }).waitFor()
      assert.equal(await page.getByText('hello from the pointer').count(), 0)
      assert.equal(await page.getByRole('navigation', { name: 'Sessions' }).count(), 0)
    })
  },
}

await mkdir('out/smoke', { recursive: true })
let failed = false
for (const [name, step] of Object.entries(steps)) {
  const at = Date.now()
  try {
    await step()
    console.log(`✓ ${name} (${((Date.now() - at) / 1000).toFixed(1)} s)`)
  } catch (error) {
    failed = true
    console.error(`✗ ${name}\n${(error as Error).stack}\n${JSON.stringify(await state().catch(String))}`)
    await picture('failed').catch(() => {})
    break
  }
}
if (failed) console.error((await readFile(join(home, 'nexus', 'service.log'), 'utf8').catch(() => 'no log')).slice(-1500))
await close(async () => {
  const pid = await enginePid()
  if (pid > 0) process.kill(pid)
  await new Promise((done) => setTimeout(done, 800))
})
await fake.close()
process.exit(failed ? 1 : 0)
