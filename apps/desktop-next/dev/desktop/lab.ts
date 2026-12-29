import { strict as assert } from 'node:assert'
import { type ChildProcess, execFile, spawn, spawnSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { mkdir, readFile, readlink } from 'node:fs/promises'
import { join } from 'node:path'
import { promisify } from 'node:util'
import { _electron, type ElectronApplication, type Page } from 'playwright-core'
import electron from 'electron'
import type { Api, CallArgs, Method } from '../../src/shared/contract'
import { startFake, type Fake } from '../fake/server'
import { launch, type Launched } from '../launch'

// What the desktop checks share. They need a bus and a screen of their own: nothing here may reach the person's.

/** Runs this script again on a bus and a screen that nobody else has. */
export function needDesk() {
  if (process.env.NEXUS_TEST_DESK) return
  const { status } = spawnSync(
    'dbus-run-session',
    ['--config-file=dev/desktop/bus.conf', '--', 'xvfb-run', '-a', '-s', '-screen 0 1440x900x24 -noreset', process.execPath, ...process.execArgv, ...process.argv.slice(1)],
    // Each app's folder is in memory: Chromium ends only after its last writes, and on a busy disk those took 20 s.
    { stdio: 'inherit', env: { ...process.env, ...(existsSync('/dev/shm') && { TMPDIR: '/dev/shm' }), NEXUS_TEST_DESK: '1', WAYLAND_DISPLAY: '', DISPLAY: '', XDG_SESSION_TYPE: 'x11' } },
  )
  process.exit(status ?? 1)
}

const run = promisify(execFile)
export interface TrayRow {
  label: string
  enabled: boolean
  rows: TrayRow[]
}
async function ask<T>(method: string, ...args: string[]): Promise<T> {
  const { stdout } = await run('dbus-send', ['--session', '--print-reply=literal', '--dest=xyz.nexus.TestDesk', '/desk', `xyz.nexus.TestDesk.${method}`, ...args.map((arg) => `string:${arg}`)])
  return JSON.parse(stdout.trim()) as T
}
export const desk = {
  async start() {
    const bus = spawn('python3', ['dev/desktop/bus.py'], { stdio: ['ignore', 'pipe', 'inherit'] })
    await new Promise((resolve, reject) => bus.stdout.once('data', resolve).once('end', () => reject(new Error('The test desktop did not start.'))))
    return () => void bus.kill()
  },
  tray: () => ask<TrayRow[] | null>('Tray'),
  clickTray: (label: string) => ask<boolean>('ClickTray', label),
  notes: () => ask<Record<string, { title: string; body: string; open: boolean }>>('Notes'),
  clearNotes: () => ask<boolean>('ClearNotes'),
  clickNote: (id: string) => ask<boolean>('ClickNote', id),
}

/** Waits until `check` stops throwing. */
export async function until<T>(check: () => Promise<T> | T, ms = 8_000): Promise<T> {
  const end = Date.now() + ms
  for (;;) {
    try {
      return await check()
    } catch (error) {
      if (Date.now() > end) throw error
      await new Promise((resolve) => setTimeout(resolve, 60))
    }
  }
}
export const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))

/** Calls main or the host as the page does. */
export const call = <M extends Method>(page: Page, method: M, ...args: CallArgs<M>) =>
  page.evaluate(([name, params]) => (window.nexus!.call as (method: string, params: unknown) => Promise<unknown>)(name, params), [method as string, args[0] as unknown] as const) as Promise<Api[M]['result']>

/** Every window as main sees it. */
export const windows = (app: ElectronApplication) =>
  app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().map((win) => ({ id: win.id, url: win.webContents.getURL(), visible: win.isVisible(), focused: win.isFocused(), bounds: win.getBounds() })))

/** Answers the next dialogs of main with these buttons, and keeps what they said. */
export const answerDialogs = (app: ElectronApplication, ...buttons: number[]) =>
  app.evaluate(({ dialog }, answers) => {
    const kept = ((globalThis as { said?: string[] }).said ??= [])
    dialog.showMessageBox = ((...args: unknown[]) => {
      kept.push((args.at(-1) as { message: string }).message)
      return Promise.resolve({ response: answers.length > 1 ? answers.shift()! : answers[0]!, checkboxChecked: false })
    }) as never
  }, buttons)
export const said = (app: ElectronApplication) => app.evaluate(() => (globalThis as { said?: string[] }).said ?? [])

/** Starts a second copy of the app with the first one's folders, and waits for its end. */
export async function secondLaunch({ app }: Launched, ...args: string[]) {
  const env = await app.evaluate(() => ({ ...process.env }))
  const second = spawn(electron as unknown as string, ['--no-sandbox', '.', ...args], { env: env as NodeJS.ProcessEnv, stdio: 'ignore' })
  const code = await new Promise((resolve) => second.once('exit', resolve))
  assert.equal(code, 0)
}

/** Ends the app as a crash or the system does, and starts it again in the same folders. */
export async function killAndReopen({ app, home }: Launched): Promise<{ app: ElectronApplication; page: Page }> {
  const env = (await app.evaluate(() => ({ ...process.env }))) as Record<string, string>
  // Without these it would open the person's own.
  for (const name of ['HOME', 'NEXUS_ELECTRON_USER_DATA', 'NEXUS_DESKTOP_DATA_DIR', 'XDG_CONFIG_HOME']) assert.ok(env[name]?.startsWith(home), `${name} is not in the test's own home`)
  assert.match(env.NEXUS_URL ?? '', /^http:\/\/(127\.0\.0\.1|localhost):/)
  const main = app.process()
  main.kill('SIGKILL')
  await until(() => assert.equal(main.signalCode, 'SIGKILL'))
  const again = await _electron.launch({ executablePath: electron as unknown as string, args: ['.'], env, timeout: 20_000 })
  const page = await again.firstWindow()
  page.setDefaultTimeout(12_000)
  await page.locator('html[data-ready]').waitFor()
  return { app: again, page }
}

export type Check = (lab: Launched & { fake: Fake; base: string }) => Promise<void>
export interface Checks {
  [name: string]: Check | { world?: string; env?: (home: string, base: string) => Promise<Record<string, string>>; run: Check }
}

/** What is left of an app that did not end: its processes, and the last lines of its log. */
async function left({ home }: Launched, own: ChildProcess) {
  const { stdout } = await run('ps', ['-eo', 'pgid,pid,ppid,etimes,stat,wchan:24,args', '--no-headers']).catch(() => ({ stdout: '' }))
  const rows = stdout.split('\n').filter((line) => Number(line.trim().split(/\s+/)[0]) === own.pid)
  // A process that the app started keeps the app's output open, and then Playwright waits for it though the app is gone.
  const main = own.exitCode === null && own.signalCode === null ? 'still runs' : `ended (${own.exitCode ?? own.signalCode})`
  const holds = await Promise.all(
    rows.map(async (row) => {
      const pid = row.trim().split(/\s+/)[1]
      const files = await Promise.all([0, 1, 2].map((at) => readlink(`/proc/${pid}/fd/${at}`).catch(() => '?')))
      return `${pid}: ${files.join(' ')}`
    }),
  )
  const log = await readFile(join(home, 'electron', 'logs', 'desktop.log'), 'utf8').catch(() => '')
  return [`The app itself ${main}. pgid, pid, parent, seconds, state, waits in, command:`, ...rows.map((row) => row.slice(0, 200)), 'Their input, output and errors:', ...holds, 'The last lines of the log:', ...log.trim().split('\n').slice(-20)].join('\n')
}

/** What a check may take. The slow ones need half a minute. */
const LONGEST = 180_000

/** Each check gets an app of its own. */
export async function runChecks(checks: Checks, asked: string[]) {
  const stop = await desk.start()
  const fake = await startFake({ pace: 0.4 })
  // `2/3` takes the second of three parts, so that parts can run side by side.
  const [, part, parts] = asked.map((word) => /^(\d+)\/(\d+)$/.exec(word)).find(Boolean) ?? []
  const words = asked.filter((word) => !/^\d+\/\d+$/.test(word))
  const queue = Object.entries(checks)
    .filter(([name]) => words.length === 0 || words.some((word) => name.includes(word)))
    .filter((_, at) => !parts || at % Number(parts) === Number(part) - 1)
  let failed = 0
  for (const [name, check] of queue) {
    const { world = 'default', env, run } = typeof check === 'function' ? { run: check } : check
    const base = fake.at(world, name.replace(/\W+/g, '-'))
    let lab: Launched | undefined
    // Playwright lets go of it when the app ends.
    let own: ChildProcess | undefined
    try {
      // The last check's notifications are not this one's.
      await desk.clearNotes()
      lab = await launch(base, '/', env && ((home) => env(home, base)))
      const here = lab
      own = here.app.process()
      const all = async () => {
        assert.ok(await here.app.evaluate(({ Notification }) => Notification.isSupported()), 'This computer shows no notifications: install libnotify4')
        await run({ ...here, fake, base })
      }
      // An app whose main process hangs answers Playwright never, so a check has an end of its own.
      const work = all()
      work.catch(() => {})
      const late = async (): Promise<never> => {
        await pause(LONGEST)
        throw new Error(`Not done after ${LONGEST / 1000} s`)
      }
      await Promise.race([work, late()])
      console.log(`✓ ${name}`)
    } catch (error) {
      failed++
      await mkdir('out/desktop', { recursive: true })
      const file = `out/desktop/${name.replace(/\W+/g, '-')}.png`
      await lab?.page.screenshot({ path: file }).catch(() => {})
      console.error(`✗ ${name}\n${String((error as Error).stack ?? error).split('\n').filter((line) => line.trim() && !line.includes('node_modules')).slice(0, 14).join('\n')}\nSee ${file}`)
    } finally {
      // A check that quits the app itself leaves nothing to close.
      const end = async () => {
        await lab?.app.evaluate(({ app }) => app.exit(0)).catch(() => {})
        await lab?.close().catch(() => {})
      }
      if ((await Promise.race([end(), pause(20_000).then(() => 'late')])) === 'late') {
        failed++
        console.error(`✗ ${name}: the app did not end\n${lab ? await left(lab, own!) : ''}`)
        own?.kill('SIGKILL')
      }
    }
  }
  await fake.close()
  stop()
  return failed
}
