import { strict as assert } from 'node:assert'
import { type ChildProcess, execFileSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { mkdir, readdir, readFile, stat, writeFile } from 'node:fs/promises'
import { connect } from 'node:net'
import { homedir } from 'node:os'
import { delimiter, join, resolve } from 'node:path'
import { gunzipSync } from 'node:zlib'
import type { ElectronApplication, Page } from 'playwright-core'
import WebSocket from 'ws'
import { openPanel } from './panel'
import { answerDialogs, call, type Checks, desk, killAndReopen, pause, said, secondLaunch, until, windows } from './lab'
import { startSite } from './site'
import { people } from '../fake/routes/account'
import { hashOf } from '../hash'
import { APP_ID } from '../../src/host/paths'
import { newIdempotencyKey } from '../../src/shared/nexus-kit/idempotency-key'
import { Client } from '../../src/shared/nexus-kit/protocol/client'
import type { OperationName, Operations } from '../../src/shared/nexus-kit/protocol/types'

const names = (page: Parameters<typeof call>[0]) => page.getByRole('navigation', { name: 'Sessions' })
/** Playwright lets go of the process when it ends, so take it before. */
const gone = (process: ChildProcess, ms?: number) => until(() => assert.equal(process.exitCode, 0), ms)
const logged = (home: string) => readFile(join(home, 'electron', 'logs', 'desktop.log'), 'utf8')
/** Looks at this computer's engine itself, after the app ended. */
const engineOf = (base: string) =>
  new Client({ client: { name: 'after', version: '0' } }, {
    open(events) {
      const socket = new WebSocket(`${base.replace('http', 'ws')}/engine`)
      socket.on('open', () => events.open()).on('message', (data) => events.text(String(data))).on('close', () => events.closed()).on('error', () => {})
      return { send: (text) => socket.send(text), close: () => socket.close() }
    },
  })
/** What went to Nexus about errors. */
const reports = async (base: string) => (await (await fetch(`${base}/test/reports`)).json()) as { kind: string }[]
/** The switch for crashes in Settings, Privacy. The one for other errors is off until it is turned on here. */
const reportsAre = async (page: Page, on: boolean) => {
  await page.evaluate(() => void (location.hash = '/settings?section=privacy'))
  await page.getByText('When off, Nexus asks after a crash.').waitFor()
  await page.getByRole('switch', { name: 'Send crash reports', checked: on }).waitFor()
  await page.getByRole('switch', { name: 'Send other error reports', checked: false }).waitFor()
}
const noTray = async (home: string, base: string) => (void home, { NEXUS_ELECTRON_TRAY: '0', NEXUS_ELECTRON_ENGINE_URL: `${base.replace('http', 'ws')}/engine` })

// A switch of organization with the real engine, as dev/core-org-switch.ts has it without a window: `probe-agent.mjs`
// plays Claude Code and calls the tools the engine gave its run. `NEXUS_HOST_BINARY` as there.
const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
const probeAgent = resolve('dev/probe-agent.mjs')
/** The real engine in the app's own home, with the made-up `claude` first on its PATH. */
const realEngine = async (home: string) => {
  if (!existsSync(host)) throw new Error(`There is no ${host}. Set NEXUS_HOST_BINARY.`)
  const bin = join(home, 'bin')
  await mkdir(bin)
  await writeFile(join(bin, 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${probeAgent}' "$@"\n`, { mode: 0o755 })
  return { NEXUS_HOST_BINARY: host, PATH: `${bin}${delimiter}${process.env.PATH}` }
}
/** The engine of the app, as its window talks to it: on its socket, with the engine's own key of this computer. */
function engineIn(env: Record<string, string>) {
  const data = env.NEXUS_DESKTOP_DATA_DIR!
  const socket = [join(env.XDG_RUNTIME_DIR!, APP_ID, 'service.sock'), join(data, 'run', 'service.sock')].find(existsSync)!
  const key = readFileSync(join(data, 'token'), 'utf8').trim()
  const client = new Client({ client: { name: 'check', version: '0' }, tokens: async () => key }, {
    open(events) {
      const ws = new WebSocket('ws://localhost/', { perMessageDeflate: false, createConnection: () => connect(socket) })
      ws.on('open', () => events.open()).on('message', (data) => events.text(String(data))).on('close', () => events.closed()).on('error', () => {})
      return { send: (text) => ws.send(text), close: () => ws.close() }
    },
  })
  const ask = <Name extends OperationName>(name: Name, args: Omit<Operations[Name]['args'], 'idempotencyKey'>) => client.call(name, { ...args, idempotencyKey: newIdempotencyKey() } as never) as Promise<Operations[Name]['answer']>
  return { ask, close: () => client.close() }
}
type Probe = { n: number; app?: number; terminals?: string; browser?: string; terminal?: string }
const probesIn = (home: string): Probe[] =>
  existsSync(join(home, 'probes.jsonl')) ? readFileSync(join(home, 'probes.jsonl'), 'utf8').trim().split('\n').filter(Boolean).map((line) => JSON.parse(line) as Probe) : []
/** The agent calls its tools once more, and says "Probe <n> done." in its session. */
async function probe(home: string, n: number) {
  writeFileSync(join(home, `probe-${n}`), '')
  return until(() => probesIn(home).find((one) => one.n === n) ?? assert.fail(`no answer to probe ${n}`), 30_000)
}
/** The run's tools work: `nexus_app` answers, its long command still runs, and `nexus_browser` sees the session's tab
 *  (by its id: the agent was not let on the site, so it is not told the address). */
function works(answer: Probe, tab: string, when: string) {
  assert.equal(answer.app, 200, `${when}: nexus_app refused the run: ${answer.terminals}`)
  assert.match(answer.terminals ?? '', /sleep 600/, `${when}: the long command is gone: ${answer.terminals}`)
  assert.doesNotMatch(answer.terminals ?? '', /"(exited|stopped|killed)"/, `${when}: the long command ended: ${answer.terminals}`)
  assert.ok(answer.browser?.includes(`\\"tab\\":\\"${tab}\\"`), `${when}: nexus_browser does not see the tab ${tab}: ${answer.browser}`)
}
/** The made-up agents that run for this home. */
const agentsOf = (home: string) =>
  readdirSync('/proc').filter((pid) => {
    try {
      const command = readFileSync(`/proc/${pid}/cmdline`, 'utf8')
      return command.includes(probeAgent) && command.includes('--input-format') && readFileSync(`/proc/${pid}/environ`, 'utf8').split('\0').includes(`HOME=${home}`)
    } catch {
      return false
    }
  }).length
/** The session's Browser tabs, as main has them. */
const tabsOf = async (page: Page, session: string) => (await call(page, 'app.web.watch', { session, on: true }))?.tabs.map(({ id, url }) => `${id} ${url}`) ?? []
/** The whole screen, websites too, which the page's own pictures do not show. */
const picture = (name: string) => {
  const folder = 'out/org-switch-electron'
  execFileSync('mkdir', ['-p', folder])
  execFileSync('import', ['-window', 'root', '-crop', '1280x820+0+0', '+repage', `${folder}/${name}.png`])
}
/** Picks an organization in the person menu, as the person does. */
async function pickIn(page: Page, name: string) {
  await page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name: /^Sam Example/ }).click()
  await page.getByRole('menuitemcheckbox', { name: new RegExp(`^${name}`) }).click()
}
/** The app is in `org`, and the person menu has settled there. */
const isIn = (page: Page, org: string) =>
  until(async () => {
    const { auth } = await call(page, 'host.state')
    assert.equal(auth.status === 'signed-in' && auth.account.org, org)
  }, 30_000)
const silent = (app: ElectronApplication) => app.evaluate(({ shell }) => void (shell.openExternal = () => Promise.resolve()))

/** One running copy, windows, the tray, quitting and crashes. */
export const life: Checks = {
  'Help records the performance: a file in Downloads with timings, and no words, names or addresses': {
    run: async ({ app, page, home }) => {
      await app.evaluate(({ app, shell }, home) => {
        app.setPath('downloads', home)
        shell.showItemInFolder = (path) => void Object.assign(globalThis, { shown: path })
      }, home)
      const press = (id: string) => app.evaluate(({ Menu }, id) => Menu.getApplicationMenu()!.getMenuItemById(id)!.click(), id)
      const offers = (id: string) => app.evaluate(({ Menu }, id) => Menu.getApplicationMenu()!.getMenuItemById(id)!.visible, id)
      await names(page).getByText('Fix the login redirect').first().waitFor()
      await press('record')
      await until(async () => assert.equal(await offers('record-stop'), true))
      await names(page).getByText('Fix the login redirect').first().click()
      await page.getByText('All 48 tests pass.').waitFor()
      await press('record-stop')
      const shown = await until(async () => {
        const path = await app.evaluate(() => (globalThis as { shown?: string }).shown)
        assert.ok(path, 'no file was shown')
        return path
      }, 60_000)
      assert.equal(await offers('record'), true)
      const text = gunzipSync(await readFile(shown)).toString()
      const { traceEvents } = JSON.parse(text) as { traceEvents: { name: string; args: { name?: string } }[] }
      const count = (name: string) => traceEvents.filter((one) => one.name === name).length
      assert.ok(count('ThreadControllerImpl::RunTask') > 100 && count('ProfileChunk') > 0 && count('Paint') > 0, `it says little: ${traceEvents.length} events`)
      assert.ok(traceEvents.some(({ args }) => args.name === 'CrRendererMain'), 'it names no thread')
      assert.ok(/"url":"index-[\w-]+\.js"/.test(text), 'it names none of our files')
      for (const word of [home, homedir(), 'login redirect', 'cs_', '://', '/session/', 'Fix the']) assert.ok(!text.includes(word), `it has "${word}"`)
    },
  },

  'a cloud that does not take the organization yet shows its sessions to read and is not asked again, and a switch opens them': {
    world: 'cloud-not-org',
    run: async ({ page, fake }) => {
      const words = page.getByText('Cloud sessions are read-only here for now.')
      await names(page).getByText('Rewrite the quick start').first().click()
      await page.getByText('It is now four steps.').waitFor()
      await words.waitFor()
      fake.asked()
      for (let n = 0; n < 3; n++) await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')))
      await pause(3_000)
      assert.equal(fake.asked().filter((path) => path === '/v1/core').length, 0, 'it asked again')
      await call(page, 'auth.switchOrg', { org: 'org_beta' })
      const open = async () => {
        // The switch opens New session, and a click before that is lost.
        await page.getByText('What should we build?').waitFor()
        // The list is put together again after the switch: rows move, and a click can land on none.
        await until(async () => {
          await names(page).getByText('Rewrite the quick start').first().click({ timeout: 2_000 })
          await page.getByText('It is now four steps.').waitFor({ timeout: 2_000 })
        }, 20_000)
      }
      await open()
      await page.locator('main textarea:not([inert] *)').waitFor()
      assert.equal(await words.count(), 0)
      // And back.
      await call(page, 'auth.switchOrg', { org: 'org_acme' })
      await names(page).getByText('Fix the login redirect').first().waitFor()
      await open()
      await words.waitFor()
    },
  },

  'a switch to another organization of the same person and back: the engine never starts over, the shell stays, the Browser keeps its tab and the agent its tools; another person stops them': {
    env: realEngine,
    run: async ({ app, page, home, env, fake, base }) => {
      await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.setBounds({ x: 0, y: 0, width: 1280, height: 820 }))
      // Each state of the engine that the window hears.
      await page.evaluate(() => {
        const seen: string[] = ((globalThis as { engineStates?: string[] }).engineStates = [])
        ;(window.nexus!.on as (event: string, listen: (view: { state: string }) => void) => void)('local.state', (view) => seen.push(view.state))
      })
      const states = () => page.evaluate(() => (globalThis as { engineStates?: string[] }).engineStates ?? [])
      const neverStarted = async (when: string) => assert.deepEqual((await states()).filter((state) => state !== 'ready'), [], `${when}: the engine started over: ${(await states()).join(' → ')}`)
      await until(async () => assert.equal((await call(page, 'host.state')).local.state, 'ready'), 60_000)
      const engine = engineIn(env)
      const site = await startSite()
      try {
        // An agent at work, in a project of the person's.
        const folder = join(home, 'oven')
        await mkdir(folder)
        const { project } = await engine.ask('addProject', { folder, picked: true })
        const { row } = await engine.ask('createSession', { project: project.id, text: 'work with the tools', agent: 'claude', provider: 'subscription:claude:own', worktree: false })
        const session = row.id
        await until(() => probesIn(home).find((one) => one.n === 0) ?? assert.fail('the agent did not start its tools'), 60_000)
        assert.match(probesIn(home)[0]!.terminal ?? '', /oven|running|sleep/i, `the long command did not start: ${JSON.stringify(probesIn(home)[0])}`)

        // The person opens its session and a page in its Browser.
        await page.evaluate((id) => void (location.hash = `/session/${id}`), session)
        await page.locator('main').getByText('work with the tools', { exact: true }).last().waitFor()
        const address = page.getByRole('textbox', { name: 'Address', exact: true })
        // A key pressed while the page still comes in is lost.
        await until(async () => {
          if (!(await address.count())) await page.keyboard.press('Control+Shift+B')
          await address.waitFor({ timeout: 2_000 })
        }, 15_000)
        await address.fill(`${site.url}/`)
        await address.press('Enter')
        const tabs = await until(async () => {
          const tabs = await tabsOf(page, session)
          assert.match(tabs.join(), new RegExp(`^\\w+ ${site.url}/$`))
          return tabs
        })
        const tab = tabs[0]!.split(' ')[0]!
        works(await probe(home, 1), tab, 'before the switch')
        await page.getByText('Probe 1 done.').waitFor()
        picture('1-session-with-a-tab')

        // The shell's sidebar, marked: a shell drawn again has none.
        const sidebar = page.getByRole('navigation', { name: 'Main' })
        await sidebar.evaluate((node) => void Object.assign(node, { checkMark: 'before the switch' }))
        const marked = () => sidebar.evaluate((node) => (node as unknown as { checkMark?: string }).checkMark)

        // To Beta Labs. Gateway answers slowly, so the menu can be seen while the app moves.
        const world = await fake.world(base)
        world.restDelay = 1_500
        await pickIn(page, 'Beta Labs')
        await page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name: /^Sam Example/ }).click()
        await page.getByRole('menuitemcheckbox', { name: /^Beta Labs/, checked: true, disabled: true }).waitFor()
        await pause(400)
        picture('2-menu-while-moving')
        await page.keyboard.press('Escape')
        await isIn(page, 'org_beta')
        world.restDelay = undefined
        await neverStarted('the switch away')
        // A session is the organization's own: the window goes to New session there (src/renderer/src/models/navigation/journal.ts).
        await until(async () => assert.equal(await hashOf(page), '#/'))
        assert.equal(await marked(), 'before the switch', 'the shell was drawn again')
        works(await probe(home, 2), tab, 'in the other organization')
        assert.deepEqual(await tabsOf(page, session), tabs, 'the Browser lost its tab')
        // The organization left says that its agent works.
        await page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name: /^Sam Example/ }).click()
        await page.getByRole('menuitemcheckbox', { name: /^Acme.*1 running/ }).waitFor({ timeout: 15_000 })
        await pause(300)
        picture('3-away-with-1-running')
        await page.keyboard.press('Escape')

        // And back, to the same page.
        await pickIn(page, 'Acme')
        await isIn(page, 'org_acme')
        await neverStarted('the switch back')
        assert.equal(await marked(), 'before the switch', 'the shell was drawn again')
        await page.evaluate((id) => void (location.hash = `/session/${id}`), session)
        works(await probe(home, 3), tab, 'back in its organization')
        await page.getByText('Probe 3 done.').waitFor()
        assert.equal(await hashOf(page), `#/session/${session}`)
        assert.deepEqual(await tabsOf(page, session), tabs, 'the Browser lost its tab')
        await pause(400)
        picture('4-back-on-the-session')
        await neverStarted('back on the session')

        // Another person signs in: the agent of the one before stops, and their Browser closes.
        assert.equal(agentsOf(home), 1)
        people(world).next = { id: 'u_ana', name: 'Ana Lima', email: 'ana@example.com' }
        await silent(app)
        await call(page, 'auth.signIn', {})
        await until(() => assert.equal(agentsOf(home), 0, 'the agent of the one before works on'), 30_000)
        await until(async () => assert.deepEqual(await tabsOf(page, session), [], 'the Browser of the one before is still there'))
      } finally {
        engine.close()
        site.close()
        writeFileSync(join(home, 'probe-end'), '')
      }
    },
  },

  'a Gateway without the core protocol: cloud sessions and chats are listed and read, and nothing is changed': {
    world: 'cloud-reads',
    run: async ({ page }) => {
      await names(page).getByText('Rewrite the quick start').first().click()
      await page.getByText('It is now four steps.').waitFor()
      await page.getByText('Cloud sessions are read-only here for now.').waitFor()
      assert.equal(await page.locator('main textarea:not([inert] *)').count(), 0)
      await names(page).getByText('Time zones in JavaScript').first().click()
      await page.getByText('keeps the wall clock').waitFor()
      await names(page).getByText('Fix the login redirect').first().click()
      await page.locator('main textarea:not([inert] *)').waitFor()
    },
  },

  'once Gateway has the core protocol, a new start of the app has the cloud sessions live': {
    world: 'cloud-reads',
    run: async (lab) => {
      const words = (page: Page) => page.getByText('Cloud sessions are read-only here for now.')
      await names(lab.page).getByText('Rewrite the quick start').first().click()
      await words(lab.page).waitFor()
      await lab.fake.switchOn(lab.base)
      const { app, page } = await killAndReopen(lab)
      try {
        await names(page).getByText('Rewrite the quick start').first().click()
        await page.getByText('It is now four steps.').waitFor()
        await page.locator('main textarea:not([inert] *)').waitFor()
        assert.equal(await words(page).count(), 0)
        assert.equal(await names(page).getByText('Rewrite the quick start').count(), 1, 'it is there twice')
      } finally {
        await app.evaluate(({ app }) => app.exit(0)).catch(() => {})
        await app.close().catch(() => {})
      }
    },
  },

  'one copy: a second launch brings the first forward, or opens a window or a link in it': async (lab) => {
    const { app } = lab
    await secondLaunch(lab)
    assert.equal((await windows(app)).length, 1)
    await secondLaunch(lab, '--new-window')
    await until(async () => assert.equal((await windows(app)).length, 2))
    await secondLaunch(lab, '--autostart')
    await pause(300)
    assert.equal((await windows(app)).length, 2)
  },

  'Mod+Shift+N opens a second window with its own view, and closing it leaves the first': async ({ app, page }) => {
    await names(page).waitFor()
    const [next] = await Promise.all([app.waitForEvent('window'), page.keyboard.press('Control+Shift+N')])
    await next.locator('html[data-ready]').waitFor()
    await next.evaluate(() => void (location.hash = '/settings'))
    await next.getByRole('heading', { name: 'Appearance' }).waitFor()
    assert.equal(await page.getByRole('heading', { name: 'Appearance' }).count(), 0)
    assert.equal((await windows(app)).length, 2)
    await next.close()
    await until(async () => assert.equal((await windows(app)).length, 1))
  },

  'a page or a main process that stands still leaves a line in the log, with nothing of the person in it': async ({ app, page, home }) => {
    const hold = () => {
      const until = Date.now() + 3_600
      while (Date.now() < until);
    }
    await names(page).waitFor()
    // Past the start, and with the window in front.
    await pause(6_000)
    await page.evaluate(() => void (location.hash = '/settings'))
    // From a timer, as code of the page would.
    await page.evaluate(() => {
      const until = performance.now() + 3_600
      setTimeout(() => {
        while (performance.now() < until);
      })
    })
    await pause(4_000)
    await app.evaluate(hold)
    const lines = await until(async () => {
      const lines = (await logged(home)).split('\n').filter((line) => line.includes('stood still'))
      assert.ok(lines.some((line) => line.includes('the page stood still')) && lines.some((line) => line.includes('the main process stood still')), lines.join('\n'))
      return lines
    }, 15_000)
    console.log(lines.join('\n'))
    for (const line of lines) assert.match(line, /^\S+ WARN the (page|main process|host process|page's picture) stood still for over \d+\.\d s [a-z ]+(; it had the processor for \d+\.\d s of it)?(; the computer was \d+% busy)?(; its code took .+)?$/)
  },

  'the tray has its rows, and they act': async ({ app, page }) => {
    const rows = await until(async () => {
      const rows = (await desk.tray())!
      assert.ok(rows.find(({ label }) => label.startsWith('Recent'))!.rows.length > 1)
      return rows
    })
    assert.deepEqual(rows.filter(({ label }) => label && !label.startsWith('Recent')).map(({ label }) => label), ['Ask Nexus', 'New Session', 'Open Nexus', 'New Window', 'Settings…', 'Send Feedback…', 'Check for Updates…', 'Quit Nexus'])
    const recent = rows.find(({ label }) => label.startsWith('Recent'))!.rows
    assert.ok(recent.length <= 5 && recent.some(({ label }) => label.endsWith('Needs input')))
    await desk.clickTray(recent[0]!.label)
    await until(async () => assert.match(await hashOf(page), /^#\/session\//))
    await desk.clickTray('Settings…')
    await until(async () => assert.match(await hashOf(page), /^#\/settings/))
    await desk.clickTray('New Window')
    await until(async () => assert.equal((await windows(app)).length, 2))
  },

  'closing the window keeps the app, and an agent goes on; the tray brings it back as it was': async ({ app, page }) => {
    const box = page.locator('main textarea:not([inert] *)')
    await box.fill('stream a lot')
    await box.press('Enter')
    await page.getByRole('heading', { name: 'Part 1', exact: true }).waitFor()
    const at = await hashOf(page)
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.close())
    await until(async () => assert.equal((await windows(app))[0]!.visible, false))
    // The page then knows that it is hidden (`document.hidden`). Playwright's own focus emulation hides that here.
    const throttled = () => app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.webContents.getBackgroundThrottling())
    assert.equal(await throttled(), true)
    await pause(2_500)
    await desk.clickTray('Open Nexus')
    await until(async () => assert.equal((await windows(app))[0]!.visible, true))
    assert.equal(await hashOf(page), at)
    assert.equal(await throttled(), false)
    // No window manager here, so nothing really minimizes.
    for (const [event, hidden] of [['minimize', true], ['restore', false]] as const) {
      await app.evaluate(({ BrowserWindow }, name) => void BrowserWindow.getAllWindows()[0]!.emit(name), event)
      assert.equal(await throttled(), hidden)
    }
    // It wrote on in the meantime.
    await page.getByRole('heading', { name: 'Part 6', exact: true }).waitFor()
  },

  'without a tray, closing the last window quits': {
    env: noTray,
    async run({ app }) {
      const process = app.process()
      await pause(400)
      await app.evaluate(({ BrowserWindow }) => void setImmediate(() => BrowserWindow.getAllWindows()[0]!.close()))
      await gone(process)
    },
  },

  'quitting asks while agents work: stay, then stop them': async ({ app, page }) => {
    await call(page, 'app.desktop.setPrefs', { keepAgents: false })
    await page.locator('main textarea:not([inert] *)').fill('stream a lot')
    await page.locator('main textarea:not([inert] *)').press('Enter')
    await page.getByRole('heading', { name: 'Part 1', exact: true }).waitFor()
    await answerDialogs(app, 2, 1)
    await until(async () => {
      await call(page, 'app.desktop.quit')
      assert.match((await said(app))[0] ?? '', /still working/)
    })
    const process = app.process()
    assert.equal(process.exitCode, null)
    await app.evaluate(({ app }) => void setImmediate(() => app.quit()))
    await gone(process)
  },

  '"Stop them and quit": the windows go at once, the agents stop behind them, and the words typed last are kept': async ({ app, page, home, fake, base }) => {
    await call(page, 'app.desktop.setPrefs', { keepAgents: false })
    const box = page.locator('main textarea:not([inert] *)')
    await box.fill('stream a lot')
    await box.press('Enter')
    await page.getByRole('heading', { name: 'Part 1', exact: true }).waitFor()
    const session = /^#?\/session\/([^/?]+)/.exec(await hashOf(page))![1]!
    await openPanel(app)
    await answerDialogs(app, 1)
    // When the question is answered, when each window goes, and when the app would end.
    // tsx puts this helper in functions, and the app does not have it.
    await app.evaluate('globalThis.__name = (value) => value')
    await app.evaluate(({ app, BrowserWindow, dialog }) => {
      const at = Object.assign(globalThis as unknown as Record<string, number>, { answered: 0, hidden: 0, left: 0 })
      const ask = dialog.showMessageBox.bind(dialog) as (...args: unknown[]) => Promise<Electron.MessageBoxReturnValue>
      dialog.showMessageBox = (async (...args: unknown[]) => ask(...args).finally(() => (at.answered = Date.now()))) as never
      for (const win of BrowserWindow.getAllWindows()) win.on('hide', () => BrowserWindow.getAllWindows().every((one) => !one.isVisible()) && (at.hidden = Date.now()))
      // Held for a moment, so that the check can read them.
      const hold = (event: Electron.Event) => {
        event.preventDefault()
        at.left ||= Date.now()
      }
      app.on('will-quit', hold)
      Object.assign(globalThis, { letGo: () => (app.off('will-quit', hold), app.quit()) })
    })
    await box.fill('typed at the very end')
    const process = app.process()
    await app.evaluate(({ app }) => void setImmediate(() => app.quit()))
    const { answered, hidden, left } = await until(async () => {
      const at = await app.evaluate(() => globalThis as unknown as Record<string, number>).then(({ answered, hidden, left }) => ({ answered: answered!, hidden: hidden!, left: left! }))
      assert.ok(at.left, 'the app does not end')
      return at
    }, 15_000)
    assert.ok(hidden >= answered && hidden - answered < 500, `the windows went ${hidden - answered} ms after the answer`)
    await app.evaluate(() => void setImmediate((globalThis as unknown as { letGo(): void }).letGo))
    await gone(process)
    assert.doesNotMatch(await logged(home), /quit: (not closed|the agents were not stopped)/)
    // The engine answered the Stop after the windows were gone and before the app ended, and the turn is over there.
    const { stops } = await fake.agent(base)
    const stopped = stops.find((one) => one.session === session)
    assert.ok(stopped, 'nothing was stopped behind them')
    assert.ok(hidden <= stopped.at && stopped.at <= left, `the windows went at ${hidden - answered}, the Stop was answered at ${stopped.at - answered} and the app ended at ${left - answered} ms`)
    const engine = engineOf(base)
    const { events } = await engine.call('listSessionEvents', { session, after: 0, limit: 500 })
    const { rows } = await engine.call('listSessions', {})
    engine.close()
    assert.equal((events.findLast(({ event }) => event.kind === 'turnEnd')?.event as { status?: string } | undefined)?.status, 'interrupted')
    assert.equal(rows.find(({ id }) => id === session)?.busy, false, 'the engine still says that it works')
    const store = join(home, 'electron', 'Local Storage', 'leveldb')
    const kept = await Promise.all((await readdir(store)).map((name) => readFile(join(store, name))))
    assert.ok(kept.some((bytes) => bytes.includes('typed at the very end') || bytes.includes(Buffer.from('typed at the very end', 'utf16le'))), 'the words are lost')
  },

  'quitting from the tray ends the app with Ask Nexus open': async ({ app, home }) => {
    await openPanel(app)
    const process = app.process()
    await desk.clickTray('Quit Nexus')
    await gone(process, 15_000)
    // By itself, not by the last resort.
    assert.doesNotMatch(await logged(home), /quit: not closed/)
  },

  'quitting ends a page that hangs, and the log names it': async ({ app, page, home }) => {
    await page.evaluate('void setTimeout(() => { for (;;); }, 0)')
    await pause(300)
    const process = app.process()
    await app.evaluate(({ app }) => void setImmediate(() => app.quit()))
    await gone(process, 20_000)
    assert.match(await logged(home), /quit: not closed after 5000 ms: app/)
  },

  'quitting past a window that refuses keeps the words typed just before': async ({ app, page, home }) => {
    await page.locator('main textarea:not([inert] *)').fill('first words')
    await pause(1_000)
    await app.evaluate(({ BrowserWindow }) => void BrowserWindow.getAllWindows()[0]!.on('close', (event) => event.preventDefault()))
    const process = app.process()
    await app.evaluate(({ app }) => void app.quit())
    await pause(3_000)
    // Its usual write would come after the end.
    await page.evaluate(() => {
      const later = window.setTimeout.bind(window)
      window.setTimeout = ((work: () => void, ms = 0) => later(work, ms + 60_000)) as typeof window.setTimeout
    })
    await page.locator('main textarea:not([inert] *)').fill('the very last words')
    await gone(process, 20_000)
    const store = join(home, 'electron', 'Local Storage', 'leveldb')
    const kept = await Promise.all((await readdir(store)).map((name) => readFile(join(store, name))))
    assert.ok(kept.some((bytes) => bytes.includes('the very last words') || bytes.includes(Buffer.from('the very last words', 'utf16le'))))
  },

  'a killed app loses at most the last second of a draft, a waiting message being changed and a file': {
    world: 'workbench',
    async run(lab) {
      const { page } = lab
      const box = (page: Page) => page.locator('main textarea:not([inert] *)').last()
      // An earlier write, so that the storage is as it is after some use.
      await box(page).fill('older words')
      await pause(3_000)
      await box(page).fill('typed just before the kill')
      await page.evaluate(() => void (location.hash = '/session/cs_bench'))
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('tab', { name: 'Files', exact: true }).click()
      await page.getByRole('treeitem', { name: /^package\.json/ }).click()
      await page.locator('.cm-content').click()
      await page.keyboard.press('Control+Home')
      await page.keyboard.type('// in a file\n')
      await page.evaluate(() => void (location.hash = '/session/cs_busy'))
      await page.getByRole('button', { name: 'Stop', exact: true }).waitFor()
      await box(page).fill('a line\nand a second')
      await box(page).press('Control+Enter')
      const waiting = page.getByRole('list', { name: 'Queued messages' })
      await waiting.getByRole('button', { name: 'Edit' }).click()
      const field = page.getByRole('textbox', { name: 'Edit the queued message' })
      // It has both lines, as the message box.
      assert.equal(await field.inputValue(), 'a line\nand a second')
      await field.press('Shift+Enter')
      await field.pressSequentially('and a third')
      await pause(1_000)
      const { app, page: later } = await killAndReopen(lab)
      try {
        const go = (to: string) => later.evaluate((to) => void (location.hash = to), to)
        await go('/')
        await until(async () => assert.equal(await box(later).inputValue(), 'typed just before the kill'))
        // Its field is gone, so its words are in the message box.
        await go('/session/cs_busy')
        await until(async () => assert.equal(await box(later).inputValue(), 'a line\nand a second\nand a third'))
        await go('/session/cs_bench')
        await later.locator('.cm-content').getByText('// in a file').waitFor()
      } finally {
        await app.evaluate(({ app }) => app.exit(0)).catch(() => {})
        await app.close().catch(() => {})
      }
    },
  },

  'a crashed page loads again by itself, and asks after the second crash': async ({ app, page, base }) => {
    await names(page).waitFor()
    await reportsAre(page, false)
    await page.evaluate(() => void (location.hash = '/settings'))
    await answerDialogs(app, 1)
    const crash = () => app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.webContents.forcefullyCrashRenderer())
    // A page asked in its last moment never answers. The next one is asked after a second.
    const text = (code: string) => app.evaluate(({ BrowserWindow }, code) => Promise.race([BrowserWindow.getAllWindows()[0]!.webContents.executeJavaScript(code) as Promise<string>, new Promise<string>((_, late) => setTimeout(late, 1_000, new Error('The page did not answer.')))]), code)
    await crash()
    await until(async () => assert.match(await text('document.body.innerText'), /Appearance/))
    // The crash is asked about on the page that came back.
    await until(async () => assert.match(await text('document.body.innerText'), /Nexus quit unexpectedly/))
    assert.deepEqual(await said(app), [])
    await crash()
    await until(async () => assert.deepEqual(await said(app), ['Nexus stopped working']))
    await until(async () => assert.match(await text('document.body.innerText'), /What should we build/))
    // Nobody turned error reports on, so nothing went out by itself.
    await pause(3_000)
    assert.deepEqual(await reports(base), [])
  },

  "a crash is sent without a question when today's app was set so": {
    env: async (home) => {
      // Where today's app keeps it on Linux: dev/env.ts names the folder.
      await mkdir(join(home, 'config', 'nexus-desktop-gpui'), { recursive: true })
      await writeFile(join(home, 'config', 'nexus-desktop-gpui', 'settings.json'), '{"errorReports":true}')
      return {}
    },
    run: async ({ app, page, base }) => {
      await names(page).waitFor()
      await reportsAre(page, true)
      // The yes was to crashes, so an error that is none stays here.
      await page.evaluate(() => void setTimeout(() => { throw new TypeError('x is not a function') }))
      await pause(4_000)
      assert.deepEqual(await reports(base), [])
      await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.webContents.forcefullyCrashRenderer())
      const sent = await until(async () => {
        const sent = await reports(base)
        assert.equal(sent.length, 1)
        return sent
      }, 30_000)
      assert.equal(sent[0]!.kind, 'crash')
      const text = await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.webContents.executeJavaScript('document.body.innerText') as Promise<string>)
      assert.doesNotMatch(text, /Nexus quit unexpectedly/)
    },
  },

  'the host process comes back after it ends, and the lists fill again': async ({ app, page }) => {
    await names(page).getByRole('button', { name: /^Fix the login redirect/ }).waitFor()
    const host = () => app.evaluate(({ app }) => app.getAppMetrics().find(({ name }) => name === 'Nexus Host')?.pid)
    const first = (await host())!
    await app.evaluate((_electron, pid) => process.kill(pid), first)
    await until(async () => assert.ok(![undefined, first].includes(await host())))
    // Its lists come over new connections.
    await until(async () => assert.equal((await call(page, 'host.state')).local.state, 'ready'))
    await page.locator('main textarea:not([inert] *)').fill('Say something')
    // Until the engine's connection is back, a send says so and keeps the text.
    await until(async () => {
      await page.locator('main textarea:not([inert] *)').press('Enter')
      await pause(700)
      assert.match(await hashOf(page), /session/)
    })
    await page.getByText('Tell me if you want the same change').waitFor()
  },

  'open at login writes and removes its file': async ({ page, home }) => {
    const file = join(home, 'config', 'autostart', 'nexus-electron.desktop')
    await call(page, 'app.desktop.setPrefs', { openAtLogin: true })
    assert.match(await readFile(file, 'utf8'), /^Exec=".+" ".+" "--autostart"$/m)
    await call(page, 'app.desktop.setPrefs', { openAtLogin: false })
    await assert.rejects(stat(file))
  },
}
