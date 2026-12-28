import { join } from 'node:path'
import type { Page } from 'playwright-core'
import { openBrowser } from '../browser'
import { startFake } from '../fake/server'
import { box, signIn } from './people'
import { startSite } from './server'

// What one tab of the app holds on the live connection: `npx tsx dev/site/tab-load.ts`, after `npm run build:site`.
// It counts the subscriptions that are open and the calls of each minute, by method. The server's limits are set by it.

interface Load {
  /** Open subscriptions by method, now. */
  open: Map<string, string>
  most: { count: number; what: string }
  calls: { at: number; name: string }[]
  sockets: number
}

/** Listens to the live connections of `page`. */
export function meter(page: Page): Load {
  const load: Load = { open: new Map(), most: { count: 0, what: '' }, calls: [], sockets: 0 }
  let line = 0
  page.on('websocket', (socket) => {
    const id = ++line
    load.sockets++
    const asked = new Map<number, { call: string; args?: { sub?: number } }>()
    socket.on('framesent', ({ payload }) => {
      const frame = JSON.parse(String(payload)) as { id?: number; call?: string; args?: { sub?: number } }
      if (!frame.call || frame.id === undefined) return
      asked.set(frame.id, { call: frame.call, args: frame.args })
      load.calls.push({ at: Date.now(), name: frame.call })
      if (frame.call === 'unwatch') load.open.delete(`${id}.${frame.args?.sub}`)
    })
    socket.on('framereceived', ({ payload }) => {
      const frame = JSON.parse(String(payload)) as { id?: number; ok?: { sub?: number }; event?: string; sub?: number }
      const call = frame.id === undefined ? undefined : asked.get(frame.id)
      if (call && call.call !== 'unwatch' && typeof frame.ok?.sub === 'number') {
        load.open.set(`${id}.${frame.ok.sub}`, call.call)
        if (load.open.size > load.most.count) load.most = { count: load.open.size, what: held(load) }
      }
      if (frame.event === 'subscriptionEnded' || frame.event === 'terminalExit') load.open.delete(`${id}.${frame.sub}`)
    })
    socket.on('close', () => {
      load.sockets--
      for (const key of load.open.keys()) if (key.startsWith(`${id}.`)) load.open.delete(key)
    })
  })
  return load
}

const tally = (names: string[]) => [...names.reduce((all, name) => all.set(name, (all.get(name) ?? 0) + 1), new Map<string, number>())].sort((a, b) => b[1] - a[1]).map(([name, times]) => (times > 1 ? `${name} ${times}` : name)).join(', ')
export const held = (load: Load) => tally([...load.open.values()])
export const asked = (load: Load, since: number) => {
  const calls = load.calls.filter(({ at }) => at >= since)
  return `${calls.length}: ${tally(calls.map(({ name }) => name))}`
}
/** The most calls in any 60 seconds. */
export const busiest = (load: Load) => Math.max(0, ...load.calls.map(({ at }) => load.calls.filter((one) => one.at >= at && one.at < at + 60_000).length))

if (process.argv[1] === import.meta.filename) {
  const fake = await startFake({ pace: 1 })
  process.on('exit', () => void fake.close())
  const site = await startSite({ fake, files: join(import.meta.dirname, '../../out/site') })
  const browser = await openBrowser()
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 }, baseURL: site.origin, reducedMotion: 'reduce' })
  const page = await context.newPage()
  page.setDefaultTimeout(20_000)
  const load = meter(page)
  let since = Date.now()
  const say = async (what: string, settle = 3_000) => {
    await page.waitForTimeout(settle)
    console.log(`${what}\n    open ${load.open.size} on ${load.sockets}: ${held(load)}\n    calls ${asked(load, since)}`)
    since = Date.now()
  }
  const step = (what: string, run: () => Promise<unknown>) => run().catch((error: unknown) => console.log(`✗ ${what}: ${String(error).split('\n')[0]}`))
  const go = (path: string) => page.evaluate((to) => (history.pushState(null, '', to), dispatchEvent(new PopStateEvent('popstate', { state: null }))), path)
  const main = page.locator('main')

  await page.goto('/app/acme')
  await signIn(page, 'Sam')
  await main.locator('textarea').waitFor()
  await say('home, just opened')
  await page.waitForTimeout(20_000)
  await say('home, 20 s untouched')
  await go('/app/acme/sessions/cs_docs')
  await page.getByText('It is now four steps.').waitFor()
  await say('a session open')
  await step('files', async () => {
    await page.getByRole('button', { name: 'Show the side pane' }).click()
    const pane = page.getByRole('complementary', { name: 'Session tools' })
    await pane.waitFor()
    await say('with the side pane')
    await page.keyboard.press('Control+Shift+D')
    await say('with the changes')
    await page.getByRole('button', { name: 'Show the side pane' }).click({ timeout: 2_000 }).catch(() => {})
    await pane.getByRole('tab', { name: 'Files', exact: true }).click()
    await pane.getByRole('treeitem').first().click()
    await say('with the files')
  })
  await step('terminals', async () => {
    await page.keyboard.press('Control+Backquote')
    await page.getByRole('tabpanel', { name: /^Terminal/ }).first().waitFor()
    await say('with one terminal')
    for (let more = 0; more < 3; more++) {
      await page.keyboard.press('Control+Shift+5')
      await page.waitForTimeout(1_200)
    }
    await say('with three terminals more')
  })
  await box(page).fill('Read the guide and say what is missing')
  await box(page).press('Enter')
  await say('an agent works, the first 60 s', 60_000)
  const rows = await page.locator('a[href*="/sessions/"], [data-session]').count()
  console.log(`    (${rows} session rows are links)`)
  for (const path of ['', '/notifications', '/library', '/projects/pr_docs', '/nexus', '/settings/assistant', '/settings/memory', '/board', '/artifacts/art_1', '/pages/pg_1']) {
    await go(`/app/acme${path}`)
    await say(`left for ${path || 'home'}`, 2_500)
  }
  for (const id of ['cs_docs', 'cs_fix', 'cs_deploy', 'cs_sync', 'cs_plan']) {
    await go(`/app/acme/sessions/${id}`)
    await page.waitForTimeout(1_200)
  }
  await say('five sessions one after another')
  await go('/app/acme')
  await say('home again')
  await page.waitForTimeout(35_000)
  await say('and 38 s later')
  console.log(`the most at once: ${load.most.count}: ${load.most.what}\nthe busiest minute: ${busiest(load)} calls`)
  await browser.close()
  await site.close()
  await fake.close()
}
