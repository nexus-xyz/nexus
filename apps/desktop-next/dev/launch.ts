import { spawnSync } from 'node:child_process'
import { _electron, type ElectronApplication, type Page } from 'playwright-core'
import electron from 'electron'
import type { Fake } from './fake/server'
import { fakeEnv, newcomer } from './env'

/** Runs this script again inside a virtual screen where there is no screen. `-noreset`: without it, that screen starts
 *  over each time its last window closes, and refuses an app that connects just then ("Missing X server"). */
export function needScreen() {
  if (process.platform !== 'linux' || process.env.DISPLAY || process.env.WAYLAND_DISPLAY) return
  const { status } = spawnSync('xvfb-run', ['-a', '-s', '-screen 0 1440x900x24 -noreset', process.execPath, ...process.execArgv, ...process.argv.slice(1)], { stdio: 'inherit' })
  process.exit(status ?? 1)
}

export interface Launched {
  app: ElectronApplication
  page: Page
  /** The app's own home folder. */
  home: string
  /** What it was started with, to start it again in the same home. */
  env: Record<string, string>
  /** From the start of the process to the first window that a person can use, in ms. */
  usable: number
  close(beforeRemove?: () => Promise<void>): Promise<void>
}

/** Opens the built app (`npm run build`) on a fake world, with nothing of the person's own. */
/** `flags`: switches of Chromium, such as a microphone that plays a file. */
export async function launch(base: string, address = '/', more?: Parameters<typeof fakeEnv>[1], flags: readonly string[] = []): Promise<Launched> {
  const { env, home, remove } = await fakeEnv(base, more)
  const startedAt = Date.now()
  const app = await _electron.launch({ executablePath: electron as unknown as string, args: [...flags, '.'], env, timeout: 20_000 })
  const page = await app.firstWindow()
  page.setDefaultTimeout(12_000)
  // The first window of a run starts slowly on a busy computer.
  await page.locator('html[data-ready]').waitFor({ timeout: 30_000 })
  // tsx puts this helper in functions, and the page does not have it.
  await page.evaluate('globalThis.__name = (value) => value')
  const usable = (await page.evaluate(() => performance.timeOrigin + performance.getEntriesByName('usable')[0]!.startTime)) - startedAt
  if (address !== '/') await page.evaluate((to) => void (location.hash = to), address)
  return {
    app,
    page,
    home,
    env,
    usable,
    async close(beforeRemove) {
      await app.close()
      await beforeRemove?.()
      await remove()
    },
  }
}

/** The first launch, with approvals from the fake instead of the person's browser. */
export async function launchOnboarding(fake: Fake, world = 'onboarding') {
  const base = fake.at(world)
  const account = await fake.world(base)
  account.signedIn = false
  delete account.rest?.planLogins
  const desktop = await launch(base, '/', (home) => newcomer(home, base))
  await desktop.app.evaluate(({ shell }) => void (shell.openExternal = async () => {}))
  return desktop
}
