import { mkdir } from 'node:fs/promises'
import { join } from 'node:path'
import type { BrowserContext, Locator, Page } from 'playwright-core'
import { build } from 'vite'
import { openBrowser, openOther } from '../browser'
import { startFake } from '../fake/server'
import { first } from './first'
import { guards } from './guards'
import { late } from './late'
import { nexusInTrouble } from './nexus'
import { inTurn, people } from './people'
import { settings } from './settings'
import { taken } from './taken'
import { startSite } from './server'

// `npm run site:check`: a person on the fake website (docs/WEB.md, "How it is proven"). The built app runs behind the
// website's own sign-in, addresses and security policy. It fails on a token in the page, on a file or call the policy
// refuses, on a wrong address and on a page wider than its window. Pictures go to out/site-shots.

const out = join(import.meta.dirname, '../../out/site-shots')
await mkdir(out, { recursive: true })
const built = process.argv.find((one) => one.startsWith('--built'))
if (!built) await build({ configFile: 'vite.site.config.ts', logLevel: 'error' })
const fake = await startFake({ pace: 0.2 })
/** `--built` takes the build that is there, `--built=<folder>` another one. */
const files = built?.split('=')[1] ?? join(import.meta.dirname, '../../out/site')
const other = process.argv.find((one) => one === '--firefox' || one === '--webkit')
const browser = await (other ? openOther(other.slice(2) as 'firefox') : openBrowser())
const failed: string[] = []
/** Safari's engine says it is a Mac, wherever it runs. Both others call what ends because the page is left an error. */
const mod = other === '--webkit' ? 'Meta' : 'Control'
const onLeaving = other === '--webkit' ? /due to access control checks|Importing a module script failed|ResizeObserver loop/ : other ? /error loading dynamically imported module/ : /^$/

/** While a step takes the network away, a part that loads late does not come. That is no error. */
let offline: Page | undefined
const partOff = /dynamically imported module/

/** What the page was given or kept: no token may be in it. */
const heard: string[] = []
function listen(page: Page) {
  page.on('pageerror', (error) => !onLeaving.test(error.message) && !(offline === page && partOff.test(error.message)) && failed.push(`error in the page: ${error.message}`))
  page.on('console', (message) => {
    heard.push(message.text())
    if (/Content Security Policy|Refused to/i.test(message.text())) failed.push(`policy: ${message.text()}`)
  })
  page.on('request', (request) => heard.push(request.url(), JSON.stringify(request.headers()), request.postData() ?? ''))
  page.on('response', (response) => /json|text|javascript/.test(response.headers()['content-type'] ?? '') && !response.url().includes('/assets/') && void response.text().then((text) => heard.push(text), () => {}))
  page.on('websocket', (socket) => {
    heard.push(socket.url())
    socket.on('framesent', ({ payload }) => heard.push(String(payload)))
    socket.on('framereceived', ({ payload }) => heard.push(String(payload)))
  })
}

/** Not all that Playwright waits for has a limit of its own, and a run holds one of the two turns of this computer. */
const LIMIT = 90_000
async function within(run: Promise<unknown>, limit: number) {
  let timer: ReturnType<typeof setTimeout> | undefined
  const late = new Promise((_, fail) => (timer = setTimeout(() => fail(new Error(`no end in ${limit / 1000} s`)), limit)))
  await Promise.race([run, late]).finally(() => clearTimeout(timer))
}

async function step(name: string, run: () => Promise<unknown>, limit = LIMIT) {
  try {
    await within(run(), limit)
    console.log(`✓ ${name}`)
  } catch (error) {
    const why = String(error).split('\n').slice(0, 14).join(' ')
    failed.push(`${name}: ${why}`)
    console.log(`✗ ${name}: ${why}`)
    const pages = browser.contexts().flatMap((context) => context.pages())
    const mark = `failed-${failed.length}`
    // A browser that stops drawing a page holds up all that waits for a frame: a click, and Playwright's own looks.
    const drawing = async (page: Page) => {
      const said = page.evaluate(`new Promise((done) => {
        let drawn = 0
        const next = () => { drawn++; requestAnimationFrame(next) }
        requestAnimationFrame(next)
        setTimeout(() => done(drawn + ' frames in a second, ' + document.visibilityState), 1000)
      })`)
      console.log(`  ${pathOf(page)}: ${String(await Promise.race([said, new Promise((late) => setTimeout(late, 3_000, 'no answer in 3 s'))]))}`)
    }
    await Promise.all(pages.map((page) => drawing(page).catch(() => {})))
    for (const [at, page] of pages.entries()) await page.screenshot({ path: join(out, `${mark}-${at + 1}-${page.viewportSize()?.width}.png`), timeout: 5_000 }).catch(() => {})
  }
}
const is = (found: unknown, wanted: unknown, what: string) => {
  if (found !== wanted) throw new Error(`${what}: ${String(found)}, not ${String(wanted)}`)
}
const pathOf = (page: Page) => page.url().replace(/^https?:\/\/[^/]+/, '')
const at = (page: Page, path: string) => page.waitForURL((url) => url.pathname + url.search + url.hash === path)
const ready = (page: Page) => page.locator('html[data-ready]').waitFor()
/** Opens an address, once more when the app's own reload was in the way. Safari's engine keeps a file that was cut off,
 *  because its page was left, as failed. The next page then loads itself again, at most once a minute (services/newBuild.ts). */
const go = (page: Page, path: string) =>
  page.goto(path).catch((error: Error) => {
    if (other !== '--webkit' || !/interrupted by another navigation/.test(error.message)) throw error
    return page.waitForLoadState().then(() => page.goto(path))
  })
const signIn = (page: Page) => page.getByRole('button', { name: 'Continue as Sam' }).click()
const person = (page: Page) => page.getByRole('button', { name: /, Acme$/ })

async function open(site: { origin: string }, size: [number, number], more: Parameters<typeof browser.newContext>[0] = {}): Promise<[BrowserContext, Page]> {
  const context = await browser.newContext({ viewport: { width: size[0], height: size[1] }, baseURL: site.origin, reducedMotion: 'reduce', acceptDownloads: true, ...more })
  const page = await context.newPage()
  page.setDefaultTimeout(30_000)
  listen(page)
  return [context, page]
}

async function walk() {
  const site = await startSite({ fake, files })
  const [context, page] = await open(site, [1440, 900])

  await step('an address opened while signed out comes back after the sign-in', async () => {
    await go(page, '/app/acme/sessions/cs_docs')
    is(pathOf(page), '/app/sign-in?redirect_url=%2Fapp%2Facme%2Fsessions%2Fcs_docs', 'sign-in')
    await signIn(page)
    await page.getByText('It is now four steps.').waitFor()
    is(pathOf(page), '/app/acme/sessions/cs_docs', 'address')
  })
  await step('the cookie cannot be read by the page', async () => is(await page.evaluate(() => document.cookie), '', 'cookie'))
  await step('old addresses open what they were for, and say the address of now', async () => {
    await go(page, '/app/acme/sessions/cloud/cs_docs')
    await at(page, '/app/acme/sessions/cs_docs')
    await page.getByText('It is now four steps.').waitFor()
    await go(page, '/app/acme/sessions/cloud')
    await at(page, '/app/acme')
    await page.locator('main textarea').waitFor()
  })
  await step('a new session starts in the cloud, with an address of its own', async () => {
    await go(page, '/app/acme')
    await page.getByRole('button', { name: 'Cloud', exact: true }).waitFor()
    is(await page.getByText(/This (computer|Mac)/).count(), 0, '"This computer"')
    await page.locator('main textarea').fill('Add a page about cookies')
    await page.locator('main textarea').press('Enter')
    await page.waitForURL(/\/app\/acme\/sessions\/(?!cs_docs)[^/]+$/)
    await page.locator('main').getByText('Add a page about cookies').first().waitFor()
  })
  await step('Back, Forward and a reload go through the views', async () => {
    const session = pathOf(page)
    await page.getByRole('tab', { name: 'Inbox' }).click()
    await at(page, '/app/acme/notifications')
    await page.goBack()
    await at(page, session)
    await page.locator('main').getByText('Add a page about cookies').first().waitFor()
    await page.goForward()
    await at(page, '/app/acme/notifications')
    await page.reload()
    await ready(page)
    is(pathOf(page), '/app/acme/notifications', 'after a reload')
    await page.goBack()
    await at(page, session)
    await page.locator('main').getByText('Add a page about cookies').first().waitFor()
  })
  await step('a menu stays open, with the rows beside it, when the view behind it comes late', async () => {
    await go(page, '/app/acme')
    await ready(page)
    await page.locator('main textarea').waitFor()
    await person(page).click()
    await page.getByRole('menuitem', { name: 'More on Nexus' }).press('ArrowRight')
    await page.getByRole('menuitem', { name: 'Meetings' }).waitFor()
    for (const name of ['Assistant', 'All sessions']) is(await page.getByRole('menuitem', { name, exact: true }).count(), 0, `${name}, which the app draws itself`)
    // A view that this page has not had yet, with a message box of its own.
    // It guards Chromium: in WebKit this passes without the rule in Composer.tsx too, though there the rows did close after Back.
    await page.evaluate(() => (history.pushState(null, '', '/app/acme/sessions/cs_docs'), dispatchEvent(new PopStateEvent('popstate', { state: null }))))
    await page.locator('main textarea[placeholder="Reply to the agent"]').waitFor({ state: 'attached' })
    await page.waitForTimeout(500)
    is(await page.getByRole('menuitem', { name: 'Meetings' }).count(), 1, 'the rows beside it')
    await page.keyboard.press('Escape')
  })
  await step('a page the website keeps opens in a tab of its own', async () => {
    await go(page, '/app/acme')
    await person(page).click()
    await page.getByRole('menuitem', { name: 'More on Nexus' }).press('ArrowRight')
    const [tab] = await Promise.all([context.waitForEvent('page'), page.getByRole('menuitem', { name: 'Meetings' }).click()])
    await tab.getByText("The website's own page").waitFor()
    is(pathOf(tab), '/app/acme/meetings', 'address')
    is(pathOf(page), '/app/acme', 'this tab')
    await tab.close()
  })
  await step('a file goes up with a message', async () => {
    await go(page, '/app/acme/sessions/cs_docs')
    await page.getByText('It is now four steps.').waitFor()
    await page.locator('main input[type=file]').setInputFiles({ name: 'log.txt', mimeType: 'text/plain', buffer: Buffer.from('one line\n') })
    await page.locator('main textarea').fill('Look at this log')
    await page.locator('main textarea').press('Enter')
    await page.locator('main').getByText('Look at this log').first().waitFor()
    // The fake's conversation does not show files, so this looks at what went out.
    if (!heard.some((text) => text.includes(Buffer.from('one line\n').toString('base64')))) throw new Error('its bytes did not go out')
  })
  await step('a session comes down as a file', async () => {
    await page.keyboard.press(`${mod}+k`)
    await page.keyboard.type('Download the')
    const [file] = await Promise.all([page.waitForEvent('download'), page.getByRole('option', { name: /Download the conversation/ }).first().click()])
    if (!/\.md$/.test(file.suggestedFilename())) throw new Error(`it is called ${file.suggestedFilename()}`)
  })
  await step('offline is said, and passes', async () => {
    offline = page
    try {
      await context.setOffline(true)
      await page.getByRole('status').filter({ hasText: /offline|Can't reach/i }).first().waitFor({ timeout: 40_000 })
      is(await page.getByText(/on this computer/).count(), 0, '"on this computer"')
    } finally {
      await context.setOffline(false)
    }
    await page.getByRole('status').filter({ hasText: /offline|Can't reach/i }).first().waitFor({ state: 'detached', timeout: 40_000 })
    offline = undefined
  })
  await step('another organization is another address', async () => {
    await person(page).click()
    await page.getByRole('menuitemcheckbox', { name: 'Beta Labs' }).click()
    await at(page, '/app/beta-labs')
    await ready(page)
  })
  await step('an organization that is not the person’s says so', async () => {
    is((await go(page, '/app/globex'))?.status(), 403, 'status')
    await page.getByText("You don't have access to globex").waitFor()
  })
  await step('the relays take no call of another site, and none without the app’s own header', async () => {
    is(await page.evaluate(async () => (await fetch('/app/api/gateway/acme/v1/orgs')).status), 403, 'without the header')
    const cookies = (await context.cookies()).map(({ name, value }) => `${name}=${value}`).join('; ')
    const other = await fetch(`${site.origin}/app/api/gateway/acme/v1/orgs`, { headers: { cookie: cookies, 'x-nexus-client': 'x', origin: 'https://evil.test', 'sec-fetch-site': 'cross-site' } })
    is(other.status, 403, 'from another site')
  })
  await step('a build that is gone loads the page again, once', async () => {
    await go(page, '/app/acme')
    await ready(page)
    await page.waitForTimeout(3_500)
    await page.evaluate(() => sessionStorage.removeItem('nexus.reloadedAt'))
    let loads = 0
    page.on('load', () => loads++)
    await page.evaluate(() => {
      const gone = new Event('vite:preloadError', { cancelable: true })
      dispatchEvent(gone)
      dispatchEvent(gone)
    })
    await page.waitForTimeout(1_500)
    await ready(page)
    await page.evaluate(() => void dispatchEvent(new Event('vite:preloadError')))
    await page.waitForTimeout(1_000)
    is(loads, 1, 'loads')
  })
  await step('a sign-in that ends while the page is open says so, and comes back to the same view', async () => {
    await go(page, '/app/acme/sessions/cs_docs')
    await page.getByText('It is now four steps.').waitFor()
    await page.locator('main textarea').fill('Half a thought')
    await page.waitForTimeout(800)
    const before = site.tokens()
    site.expire()
    await page.getByText('Your sign-in expired').waitFor()
    await page.screenshot({ path: join(out, 'expired.png') })
    await page.getByRole('button', { name: 'Sign in' }).click()
    await signIn(page)
    await at(page, '/app/acme/sessions/cs_docs')
    await page.getByText('It is now four steps.').waitFor()
    is(await page.locator('main textarea').inputValue(), 'Half a thought', 'the draft')
    tokens.push(...before)
  })
  await step('someone who is taken out of the organization reads that', async () => {
    site.takeOut()
    await page.getByText('You no longer have access to acme').waitFor()
    await page.screenshot({ path: join(out, 'no-access.png') })
    await page.getByRole('button', { name: 'Use another account' }).click()
    await at(page, '/app/sign-in')
  })
  tokens.push(...site.tokens())
  await step('no token was ever in the page', async () => {
    if (tokens.length < 2) throw new Error('no token to look for')
    const kept = await context.storageState()
    const all = [...heard, JSON.stringify(kept.origins)].join('\n')
    if (heard.length < 200) throw new Error(`only ${heard.length} things heard`)
    for (const token of tokens) if (all.includes(token)) throw new Error('a token is in it')
    // The words around it, without what comes after: a log may not have the token either.
    const at = all.search(/Bearer (?!\$\{)/)
    if (at >= 0) throw new Error(`"Bearer" is in it, after ${JSON.stringify(all.slice(Math.max(0, at - 80), at))}`)
  })
  await context.close()
  await site.close()
}
const tokens: string[] = []

/** Each size in both themes. No page is wider than its window. */
async function look(name: string, size: [number, number], more = {}) {
  const site = await startSite({ fake, files })
  const [context, page] = await open(site, size, more)
  /** What each view shows once it is there. */
  const shows: Record<string, () => Locator> = {
    home: () => page.locator('main textarea'),
    session: () => page.getByText('It is now four steps.'),
    inbox: () => page.getByRole('main'),
    library: () => page.getByRole('main').getByText('Make something new'),
    project: () => page.getByRole('main').getByText('Repositories (1)'),
  }
  const views = { home: '/app/acme', session: '/app/acme/sessions/cs_docs', inbox: '/app/acme/notifications', library: '/app/acme/library', project: '/app/acme/projects/pr_docs' }
  await page.goto('/app/acme')
  await signIn(page)
  await ready(page)
  for (const [view, path] of Object.entries(views))
    await step(`${name}: ${view}`, async () => {
      await page.goto(path)
      await ready(page)
      await shows[view]!().first().waitFor()
      await page.waitForTimeout(900)
      for (const theme of ['light', 'dark'] as const) {
        await page.emulateMedia({ colorScheme: theme, reducedMotion: 'reduce' })
        await page.waitForTimeout(150)
        await page.screenshot({ path: join(out, `${view}.${name}.${theme}.png`) })
      }
      const wide = await page.evaluate(() => Math.max(document.documentElement.scrollWidth, ...Array.from(document.querySelectorAll('main, main *')).filter((one) => one.checkVisibility() && !one.closest('.scroll-x, pre, table, [inert]')).map((one) => one.getBoundingClientRect().right)) - innerWidth)
      if (wide > 1) throw new Error(`${wide} px wider than the window`)
    })
  await step(`${name}: the session's tools and the palette fit`, async () => {
    await page.goto(views.session)
    await page.getByText('It is now four steps.').waitFor()
    await page.getByRole('button', { name: 'Show the side pane' }).click()
    const pane = page.getByRole('complementary', { name: 'Session tools' })
    await pane.waitFor()
    await page.waitForTimeout(700)
    await page.screenshot({ path: join(out, `pane.${name}.dark.png`) })
    const box = (await pane.boundingBox())!
    if (box.x < -1 || box.x + box.width > size[0] + 1) throw new Error(`the pane is at ${box.x} to ${box.x + box.width}`)
    await page.getByRole('button', { name: 'Close the pane' }).click()
    await page.keyboard.press(`${mod}+k`)
    await page.getByRole('dialog').waitFor()
    await page.waitForTimeout(300)
    await page.screenshot({ path: join(out, `palette.${name}.dark.png`) })
    await page.keyboard.press('Escape')
  })
  if (size[0] < 700)
    await step(`${name}: the sidebar opens over the page, and a press on a session closes it`, async () => {
      await page.goto('/app/acme')
      await ready(page)
      await page.getByRole('button', { name: /sidebar/i }).first().click()
      await page.getByRole('navigation').or(page.getByText('Work', { exact: true })).first().waitFor()
      await page.waitForTimeout(300)
      await page.screenshot({ path: join(out, `sidebar.${name}.dark.png`) })
      await page.getByText('Rewrite the quick start').first().click()
      await at(page, '/app/acme/sessions/cs_docs')
      await page.getByText('It is now four steps.').waitFor()
      await page.locator('main textarea').click()
    })
  await context.close()
  await site.close()
}

/** A session with no project is shared and closed again, over the website's relay. */
async function share() {
  const site = await startSite({ fake, files, world: 'share' })
  const [context, page] = await open(site, [1440, 900], other ? {} : { permissions: ['clipboard-read', 'clipboard-write'] })
  const box = page.getByRole('dialog', { name: 'Share session' })
  await step('a session is shared with the organization, its link is the one the server gave, and Stop sharing ends it', async () => {
    await page.goto('/app/acme/sessions/ch_trip')
    await signIn(page)
    await page.getByRole('main').getByRole('button', { name: 'Share', exact: true }).click()
    await box.getByRole('radio', { name: /^Anyone at Acme/ }).click()
    await box.getByRole('button', { name: 'Share', exact: true }).click()
    await box.getByText('Anyone at Acme can open it').waitFor()
    if (!other) {
      await box.getByRole('button', { name: 'Copy link' }).click()
      await page.getByText('Link copied').waitFor()
      is(await page.evaluate(() => navigator.clipboard.readText()), 'https://nexus.example/a/art_ch_trip_1', 'link')
    }
    await box.getByRole('button', { name: 'Stop sharing' }).click()
    await box.getByRole('button', { name: 'Stop sharing' }).last().click()
    await box.getByText('Anyone at Acme can open it').waitFor({ state: 'detached' })
    await box.getByRole('radiogroup').waitFor()
  })
  await context.close()
  await site.close()
}

/** The website's links to one message, and to one filter of the Inbox. */
async function links() {
  const site = await startSite({ fake, files, world: 'linked' })
  const [context, page] = await open(site, [1440, 900])
  await step('a link to a message opens the session there, and keeps its address', async () => {
    await page.goto('/app/acme/sessions/ch_route#m-chm_10')
    await signIn(page)
    // The first messages of a long session are not in the page when it opens at its end.
    await page.getByRole('log').getByText('What is at stop 5?').waitFor()
    is(pathOf(page), '/app/acme/sessions/ch_route#m-chm_10', 'address')
  })
  await step('a link to a reply in a channel marks it in its thread', async () => {
    await page.goto('/app/acme/board/general?thread=hello&message=m25')
    await page.getByRole('log', { name: 'Replies' }).locator('[aria-current="true"]').getByText('The quick start is much shorter').waitFor()
  })
  await step('the Inbox opens at a filter of the website', async () => {
    await page.goto('/app/acme/notifications?tab=system')
    await ready(page)
    is(pathOf(page), '/app/acme/notifications?tab=system', 'address')
    await page.getByRole('main').getByRole('heading', { name: 'Inbox' }).waitFor()
  })
  await context.close()
  await site.close()
}

const only = process.argv.find((one) => one.startsWith('--only='))?.slice(7).split(',')
const tools = { step, open, start: (world?: string) => startSite({ fake, files, world }) }
const parts: Record<string, () => Promise<void>> = {
  walk: () => inTurn(walk),
  share: () => inTurn(share),
  links: () => inTurn(links),
  people: () => people(tools),
  first: () => first(tools),
  guards: () => guards(tools),
  taken: () => taken(tools),
  nexus: () => nexusInTrouble(tools),
  late: () => late(tools),
  settings: () => settings(tools),
  desktop: () => inTurn(() => look('desktop', [1440, 900])),
  tablet: () => inTurn(() => look('tablet', [820, 1180], { hasTouch: true })),
  phone: () => inTurn(() => look('phone', [390, 844], { hasTouch: true, isMobile: other !== '--firefox', deviceScaleFactor: 2 })),
}
/** The first pages that a machine draws in Safari's engine get no frame for many seconds, four at once up to 18, and a click waits for one. So one page is drawn alone first. */
async function drawnOnce() {
  const site = await startSite({ fake, files, world: 'share' })
  const [context, page] = await open(site, [1440, 900])
  await page.goto('/app/acme/sessions/ch_trip')
  await signIn(page)
  await page.getByRole('main').getByRole('button', { name: 'Share', exact: true }).click()
  await page.getByRole('dialog', { name: 'Share session' }).waitFor()
  await context.close()
  await site.close()
}
if (other === '--webkit') await drawnOnce().catch((error) => console.log(`  the first page: ${String(error).slice(0, 300)}`))
await Promise.all(Object.entries(parts).map(([name, run]) => (!only || only.includes(name)) && run()))
await Promise.all([browser.close(), fake.close()])
if (failed.length) console.error(`\n${failed.length} failed:\n${[...new Set(failed)].join('\n')}`)
process.exit(failed.length ? 1 : 0)
