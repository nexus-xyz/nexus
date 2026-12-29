import { strict as assert } from 'node:assert'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import { cp, mkdir, writeFile } from 'node:fs/promises'
import { dirname, join, relative, resolve } from 'node:path'
import electron from 'electron'
import { _electron, type ElectronApplication, type Page } from 'playwright-core'
import { fakeEnv } from './env'
import { startFake } from './fake/server'
import { needScreen } from './launch'

// An administrator allows no sessions on this computer (`AllowLocalCache` off): the built app (`npm run build` first)
// starts no engine, copies nothing of the installed app and deletes nothing. The policy is a made-up one in the
// environment, which only a build that is not installed reads. This computer's own policy is never touched.
//
//   NEXUS_HOST_BINARY=<…/nexus-host> NEXUS_FAKE_CLAUDE=<…/fake-claude> npx tsx dev/core-not-allowed.ts

const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
const agent = resolve(process.env.NEXUS_FAKE_CLAUDE ?? join(dirname(host), 'fake-claude'))
for (const binary of [host, agent]) if (!existsSync(binary)) throw new Error(`There is no ${binary}. Set NEXUS_HOST_BINARY and NEXUS_FAKE_CLAUDE.`)
needScreen()

const OFF = { NEXUS_ELECTRON_POLICY: '{"AllowLocalCache":"0"}' }
const LINE = "Your organization doesn't allow sessions on this computer."
const fake = await startFake()
// One server for both homes: a session shows only under the one it is of.
const server = fake.at('empty')
const newHome = (more: Record<string, string> = {}) =>
  fakeEnv(server, async (home) => {
    await mkdir(join(home, 'bin'))
    await writeFile(join(home, 'bin', 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${join(import.meta.dirname, 'core-agent.mjs')}' '${agent}' "$@"\n`, { mode: 0o755 })
    return { NEXUS_HOST_BINARY: host, PATH: `${join(home, 'bin')}:/usr/bin:/bin`, ...more }
  })
const pause = (ms: number) => new Promise((done) => setTimeout(done, ms))
async function until(what: string, look: () => unknown, limit = 45_000) {
  for (const end = Date.now() + limit; !(await look()); await pause(100)) assert.ok(Date.now() < end, `${what}: not in ${limit / 1000} s`)
}

/** Every process that works in this home's engine folder. */
const engines = (home: string) =>
  readdirSync('/proc').filter((pid) => {
    if (!/^\d+$/.test(pid)) return false
    try {
      return readFileSync(`/proc/${pid}/cmdline`, 'utf8').split('\0').includes(join(home, 'nexus'))
    } catch {
      return false
    }
  })
// Not of a session, so the policy lets them be: the app's window and log, what Chromium and the system's libraries keep,
// and beside the sign-in whose it is, the organization that was open and which plan accounts there are. Each by its
// full path: any other file counts.
const APART = new Set(['electron', 'cache', 'bin', '.cache', '.pki', 'data/pki', 'config/xyz.nexus.desktop-electron/last-account.json', 'config/xyz.nexus.desktop-electron/last-organization.json', 'config/xyz.nexus.desktop-electron/plans.json'])
/** The other files of a home, with what is in them. */
function files(home: string): Record<string, string> {
  const found: Record<string, string> = {}
  const walk = (folder: string) => {
    for (const name of readdirSync(folder)) {
      const path = join(folder, name)
      const about = statSync(path, { throwIfNoEntry: false })
      if (APART.has(relative(home, path)) || !about) continue
      if (about.isDirectory()) walk(path)
      else if (about.isFile()) found[relative(home, path)] = createHash('sha256').update(readFileSync(path)).digest('hex')
    }
  }
  walk(home)
  return found
}

async function open<T>(env: Record<string, string>, look: (page: Page, app: ElectronApplication) => Promise<T>): Promise<T> {
  const app = await _electron.launch({ executablePath: electron as unknown as string, args: ['.'], env, timeout: 30_000 })
  try {
    const page = await app.firstWindow()
    page.setDefaultTimeout(30_000)
    await page.locator('html[data-ready]').waitFor()
    return await look(page, app)
  } finally {
    await app.close()
  }
}
const list = (page: Page) => page.getByRole('navigation', { name: 'Sessions' })

/** What a person sees: the cloud to pick, one line about this computer, and nothing that loads, fails or asks for a try. */
async function looksRight(page: Page, picture: string) {
  await page.getByText('What should we build?').waitFor()
  await page.waitForFunction(() => !document.querySelector('main .animate-spin'))
  await page.getByRole('button', { name: 'Cloud', exact: true }).click()
  const here = page.getByRole('menuitemcheckbox', { name: /^Local/ })
  await here.getByText(LINE).waitFor()
  assert.equal(await here.getAttribute('aria-disabled'), 'true')
  assert.equal(await page.getByRole('menuitemcheckbox', { name: /^Cloud/ }).getAttribute('aria-checked'), 'true')
  await page.screenshot({ path: `out/smoke/not-allowed-${picture}.png` })
  await page.keyboard.press('Escape')
  assert.equal(await page.getByRole('button', { name: 'Try again' }).count(), 0)
  assert.equal(await page.getByRole('alert').count(), 0)
  assert.equal(await list(page).locator('[aria-busy="true"], .animate-pulse').count(), 0, 'the sidebar still loads')
}
/** Looks at the processes all the while. */
async function noEngine(home: string, during: () => Promise<unknown>) {
  const seen = new Set<string>()
  const timer = setInterval(() => engines(home).forEach((pid) => seen.add(pid)), 25)
  try {
    await during()
  } finally {
    clearInterval(timer)
  }
  assert.deepEqual([...seen], [], 'an engine ran')
}

await mkdir('out/smoke', { recursive: true })
const one = await newHome()
const project = join(one.home, 'bakery')
await mkdir(project)
await writeFile(join(project, 'README.md'), '# Bakery\n')
const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=Test', '-c', 'user.email=test@example.com', ...args], { cwd: project, stdio: 'ignore', env: { ...process.env, HOME: one.home } })
git('init', '-b', 'main')
git('add', '.')
git('commit', '-m', 'First')
const installed = join(one.home, 'installed')
const two = await newHome({ NEXUS_CARRY_FROM: installed })

const steps: Record<string, () => Promise<unknown>> = {
  'first a computer where sessions are allowed: one is there, and its engine outlives the app': async () => {
    await open(one.env, async (page, app) => {
      await app.evaluate(({ dialog }, folder) => void (dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] })), project)
      await page.getByText('What should we build?').waitFor()
      await page.getByRole('button', { name: 'New', exact: true }).click()
      await page.getByRole('menuitem', { name: 'New project from a folder…' }).click()
      const group = list(page).getByRole('region', { name: 'bakery', exact: true })
      await group.waitFor()
      await group.getByRole('button', { name: 'New session in bakery' }).click({ force: true })
      const box = page.locator('main textarea:not([inert] *)')
      await box.fill('alpha bread')
      await box.press('Enter')
      await page.getByRole('log').getByText(/^Worked for/).last().waitFor()
    })
    assert.equal(engines(one.home).length, 1)
  },
  'then the policy: nobody uses the engine from before, and it goes once it has nothing to do': async () => {
    await open({ ...one.env, ...OFF }, async (page) => {
      await looksRight(page, 'before')
      assert.equal(await list(page).getByText('alpha bread').count(), 0)
      await until('the engine from before ends', () => engines(one.home).length === 0, 60_000)
    })
  },
  'no engine starts, and every file on the disk stays as it was': async () => {
    const before = files(one.home)
    assert.ok(Object.keys(before).some((name) => name.endsWith('workbench.sqlite3')), 'there is no store to look at')
    await noEngine(one.home, () =>
      open({ ...one.env, ...OFF }, async (page) => {
        await looksRight(page, 'again')
        // Every way that asks for the engine once more.
        await page.evaluate(() => (window as unknown as { nexus: { call(method: string): Promise<unknown> } }).nexus.call('local.retry'))
        await page.reload()
        await looksRight(page, 'reloaded')
        await pause(3_000)
      }),
    )
    assert.deepEqual(files(one.home), before)
  },
  'a new computer with today’s app on it: nothing is copied, and no file of a session is made': async () => {
    await cp(join(one.home, 'nexus'), installed, { recursive: true, filter: (path) => statSync(path).isDirectory() || statSync(path).isFile() })
    const [mine, theirs] = [files(two.home), files(installed)]
    await noEngine(two.home, () => open({ ...two.env, ...OFF }, async (page) => (await looksRight(page, 'new'), await pause(3_000))))
    assert.deepEqual(files(two.home), mine)
    assert.deepEqual(files(installed), theirs)
  },
  'without the policy again, the sessions are there: the kept one, and the one of today’s app': async () => {
    const isThere = (picture: string) => async (page: Page) => {
      try {
        await list(page).getByText('alpha bread').first().waitFor()
      } catch (error) {
        await page.screenshot({ path: `out/smoke/not-allowed-${picture}.png` })
        throw new Error(`${picture}: ${(error as Error).message}\n${await list(page).innerText()}`, { cause: error })
      }
    }
    await open(one.env, isThere('kept'))
    // So the step before this one would have seen a copy.
    await open(two.env, isThere('brought-over'))
  },
}

let failed = false
try {
  for (const [name, step] of Object.entries(steps)) {
    try {
      await step()
      console.log(`✓ ${name}`)
    } catch (error) {
      failed = true
      console.log(`✗ ${name}\n  ${(error as Error).message}`)
      for (const { home } of [one, two]) {
        const log = join(home, 'electron', 'logs', 'desktop.log')
        if (existsSync(log)) console.log(readFileSync(log, 'utf8').split('\n').slice(-15).join('\n'))
      }
      break
    }
  }
} finally {
  await one.remove()
  await two.remove()
}
process.exit(failed ? 1 : 0)
