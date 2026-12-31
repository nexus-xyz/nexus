import { join } from 'node:path'
import type { BrowserContext, Page } from 'playwright-core'
import { build } from 'vite'
import { openBrowser } from '../browser'
import { startFake } from '../fake/server'
import { signIn } from './people'
import { startSite } from './server'

// What each page asks of Nexus when it opens: `npx tsx dev/site/load.ts`, a part of `npm run check`. It fails when a
// page asks for the same thing twice: read it where the others read it (one query key, or `rest.shared`).
// `--built` takes out/site as it is, `--idle` also counts a page at rest, `--slow` times it at 100 ms.

export const PAGES = ['', '/sessions/cs_docs', '/notifications', '/library', '/nexus', '/bots', '/artifacts', '/pages', '/skills', '/board', '/overview', '/models', '/repositories', '/members', ...['assistant', 'preferences', 'connectors', 'general', 'data', 'members', 'teams', 'budgets', 'model-policy', 'providers', 'repositories', 'design-systems', 'audit', 'account', 'subscriptions', 'voice', 'privacy', 'instructions', 'advanced', 'memory', 'shared-memory', 'schedules', 'cloud-machines', 'cloud-sleep', 'connector-rules', 'catalog', 'skill-library', 'skill-requests'].map((one) => `/settings/${one}`), ...['', '/breakdown', '/adoption', '/calls', '/coding-agents', '/cloud', '/artifacts'].map((one) => `/usage${one}`)]

interface Asked {
  at: number
  /** `GET /v1/tenants/me`, with its query: two different questions are not one asked twice. */
  what: string
}

function meter(page: Page) {
  const rest: Asked[] = []
  const live: Asked[] = []
  page.on('request', (request) => {
    const found = /\/app\/api\/(?:gateway|board)\/[^/]+(\/.*)$/.exec(request.url())
    if (found) rest.push({ at: Date.now(), what: `${request.method()} ${found[1]}` })
  })
  page.on('response', (response) => process.argv.includes('--list') && response.status() >= 400 && console.log(response.status(), response.url()))
  page.on('websocket', (socket) => socket.on('framesent', ({ payload }) => {
    const { call, args } = JSON.parse(String(payload)) as { call?: string; args?: unknown }
    if (call) live.push({ at: Date.now(), what: `${call} ${JSON.stringify(args ?? {})}` })
  }))
  return { rest, live }
}

export const twice = (asked: Asked[]) => {
  const times = new Map<string, number>()
  for (const { what } of asked) if (what.startsWith('GET ')) times.set(what, (times.get(what) ?? 0) + 1)
  return [...times].filter(([, n]) => n > 1).map(([what, n]) => `${what.slice(4)} ${n}`)
}

if (process.argv[1] === import.meta.filename) {
  const has = (flag: string) => process.argv.includes(flag)
  const only = process.argv.find((one) => one.startsWith('--only='))?.slice(7).split(',')
  const out = join(import.meta.dirname, has('--built') ? '../../out/site' : '../../out/.cache/asks')
  if (!has('--built')) await build({ configFile: 'vite.site.config.ts', logLevel: 'error', build: { outDir: out } })
  const fake = await startFake({ pace: 1 })
  process.on('exit', () => void fake.close())
  const site = await startSite({ fake, files: out })
  const browser = await openBrowser()
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 }, baseURL: site.origin, reducedMotion: 'reduce' })
  const page = await context.newPage()
  page.setDefaultTimeout(30_000)
  await page.goto('/app/acme')
  await signIn(page, 'Sam')
  await page.locator('html[data-ready]').waitFor()
  await page.close()

  const failed: string[] = []
  console.log('| Page | Calls | Live messages | Asked twice |\n|---|---|---|---|')
  const wanted = has('--no-pages') ? [] : PAGES.filter((one) => !only || only.includes(one || '/'))
  const rows = new Map<string, string>()
  const look = async (path: string, context: BrowserContext) => {
    const tab = await context.newPage()
    const { rest, live } = meter(tab)
    await tab.goto(`/app/acme${path}`)
    await tab.locator('html[data-ready]').waitFor()
    // Until nothing new was asked for 3 s: on a busy computer the late parts of a page come late.
    let all = 0
    tab.on('request', () => all++)
    for (let was = -1, since = Date.now(); Date.now() - since < 3_000 && rest.length < 100; await tab.waitForTimeout(100)) {
      if (was === all + live.length) continue
      was = all + live.length
      since = Date.now()
    }
    const again = twice(rest)
    if (again.length) failed.push(`${path || '/'}: ${again.join(', ')}`)
    rows.set(path, `| ${path || '/'} | ${rest.length} | ${live.length} | ${again.join(', ') || 'nothing'} |`)
    if (has('--list')) console.log([path || '/', ...rest.map(({ what }) => what), ...live.map(({ what }) => `live ${what}`)].join('\n'))
    await tab.close()
  }
  // A few side by side: each waits 3 s for what comes late. A browser of its own each, or the streams that stay open
  // take all six connections to the site.
  const next = [...wanted]
  const signedIn = await context.storageState()
  // GitHub runs this check alone. At home it shares the computer with the rest of `npm run check`.
  const side = Number(process.env.SIDE ?? (process.env.GITHUB_ACTIONS ? 14 : 6))
  await Promise.all(Array.from({ length: side }, async () => {
    const own = await browser.newContext({ viewport: { width: 1440, height: 900 }, baseURL: site.origin, reducedMotion: 'reduce', storageState: signedIn })
    for (let path = next.shift(); path !== undefined; path = next.shift()) await look(path, own)
    await own.close()
  }))
  console.log(['| Page | Calls | Live messages | Asked twice |', '|---|---|---|---|', ...wanted.map((path) => rows.get(path))].join('\n'))

  // One tab that goes through Settings and Usage, as a person does.
  if (has('--walk')) {
    const tab = await context.newPage()
    const { rest } = meter(tab)
    await tab.goto('/app/acme/settings/general')
    await tab.locator('html[data-ready]').waitFor()
    for (const path of PAGES.filter((one) => /^\/(settings|usage)/.test(one))) {
      await tab.evaluate(`history.pushState(null, '', '/app/acme${path}'); dispatchEvent(new PopStateEvent('popstate', { state: null }))`)
      await tab.waitForTimeout(1_500)
    }
    const times = new Map<string, number>()
    for (const { what } of rest) times.set(what, (times.get(what) ?? 0) + 1)
    console.log(`walk: ${rest.length} calls\n${[...times].filter(([, n]) => n > 1).sort((a, b) => b[1] - a[1]).map(([what, n]) => `    ${n} ${what}`).join('\n')}`)
    await tab.close()
  }

  if (has('--idle'))
    for (const path of ['', '/sessions/cs_docs']) {
      const tab = await context.newPage()
      const { rest, live } = meter(tab)
      await tab.goto(`/app/acme${path}`)
      await tab.locator('html[data-ready]').waitFor()
      await tab.waitForTimeout(5_000)
      const since = Date.now()
      await tab.waitForTimeout(125_000)
      const late = (all: Asked[]) => all.filter(({ at }) => at >= since)
      console.log(`idle ${path || '/'}: ${(late(rest).length / 2.083).toFixed(1)} calls and ${(late(live).length / 2.083).toFixed(1)} live messages a minute: ${[...late(rest), ...late(live)].map(({ what }) => what.slice(0, 60)).join('; ')}`)
      // Away for half a minute, and back.
      // A text, not a function: the runner's build would put a helper of its own into a function.
      const see = (hidden: boolean) => tab.evaluate(`Object.defineProperty(document, 'hidden', { configurable: true, get: () => ${hidden} }); Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => '${hidden ? 'hidden' : 'visible'}' }); document.dispatchEvent(new Event('visibilitychange'))`)
      await see(true)
      const gone = Date.now()
      await tab.waitForTimeout(35_000)
      const away = [...rest, ...live].filter(({ at }) => at >= gone).length
      const back = Date.now()
      await see(false)
      await tab.waitForTimeout(3_000)
      console.log(`    hidden 35 s: ${away}; back: ${[...rest, ...live].filter(({ at }) => at >= back).map(({ what }) => what.slice(0, 60)).join('; ') || 'nothing'}`)
      await tab.close()
    }

  if (has('--slow'))
    for (const path of ['', '/sessions/cs_docs']) {
      const times: number[] = []
      for (let run = 0; run < 3; run++) {
        // A first visit: nothing kept of the last one.
        const fresh = await browser.newContext({ viewport: { width: 1440, height: 900 }, baseURL: site.origin, reducedMotion: 'reduce', storageState: await context.storageState() })
        const tab = await fresh.newPage()
        const net = await fresh.newCDPSession(tab)
        await net.send('Network.enable')
        await net.send('Network.emulateNetworkConditions', { offline: false, latency: 100, downloadThroughput: -1, uploadThroughput: -1 })
        const start = Date.now()
        await tab.goto(`/app/acme${path}`)
        await tab.locator('main textarea[data-composer]').first().waitFor()
        times.push(Date.now() - start)
        await fresh.close()
      }
      console.log(`usable at 100 ms, ${path || '/'}: ${times.sort((a, b) => a - b)[1]} ms (${times.join(', ')})`)
    }

  await browser.close()
  await site.close()
  if (failed.length) console.log(`\nAsked twice:\n${failed.join('\n')}`)
  process.exit(failed.length ? 1 : 0)
}
