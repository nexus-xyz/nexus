import { existsSync, readdirSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { type Browser, chromium, type firefox, type webkit } from 'playwright-core'

/** Playwright's Chromium, without a download: any version that is on this computer. `args`: switches for a microphone that plays a file. */
export function openBrowser(args: string[] = []): Promise<Browser> {
  const cache = process.env.PLAYWRIGHT_BROWSERS_PATH ?? join(homedir(), '.cache', 'ms-playwright')
  // The small headless one has no microphone.
  const whole = args.length > 0
  const builds = existsSync(cache) ? readdirSync(cache).filter((name) => (whole ? /^chromium-\d+$/ : /^chromium_headless_shell-\d+$/).test(name)) : []
  const found = builds
    .sort()
    .reverse()
    .flatMap((name) => readdirSync(join(cache, name)).map((folder) => join(cache, name, folder)))
    .flatMap((folder) => (whole ? ['chrome'] : ['chrome-headless-shell', 'headless_shell']).map((file) => join(folder, file)))
    .find((path) => existsSync(path))
  return chromium.launch({ executablePath: found, args: whole ? ['--headless=new', ...args] : args })
}

/** Firefox, or Safari's engine: what a website also gets. Each fits one version of Playwright: PLAYWRIGHT_DRIVER is the folder of that playwright-core. */
export async function openOther(name: 'firefox' | 'webkit'): Promise<Browser> {
  const cache = process.env.PLAYWRIGHT_BROWSERS_PATH ?? join(homedir(), '.cache', 'ms-playwright')
  const build = (existsSync(cache) ? readdirSync(cache) : []).filter((one) => one.startsWith(`${name}-`) && /^\d+$/.test(one.slice(name.length + 1))).sort().at(-1)
  if (!build) throw new Error(`${name} is not in ${cache}`)
  const driver = (await import(process.env.PLAYWRIGHT_DRIVER ? join(process.env.PLAYWRIGHT_DRIVER, 'index.mjs') : 'playwright-core')) as { firefox: typeof firefox; webkit: typeof webkit }
  return driver[name].launch({ executablePath: join(cache, build, name === 'firefox' ? 'firefox/firefox' : 'pw_run.sh') })
}
