import type { BrowserContext, Page } from 'playwright-core'
import type { Site } from './server'

// Two people at one browser, and tabs that were open before (docs/WEB.md, "Whose tab it is"). A part of `site:check`.

type Each = (name: string, run: (site: Site, context: BrowserContext, page: Page) => Promise<void>, more?: { deaf?: boolean; limit?: number; world?: string }) => Promise<void>
interface Tools {
  step(name: string, run: () => Promise<unknown>, limit?: number): Promise<void>
  open(site: Site, size: [number, number]): Promise<[BrowserContext, Page]>
  /** `world`: another one than the ordinary day (dev/fake/worlds). */
  start(world?: string): Promise<Site>
}

/** `CASE=<words>`: only the cases with these words in their name. */
const CASE = process.env.CASE ?? ''

/** Its own browser profile and website for each case. `deaf`: tabs hear nothing of each other, so only the server can tell. */
export const eachOf =
  ({ step, open, start }: Tools): Each =>
  async (name, run, { deaf = false, limit, world } = {}) => {
    if (!name.includes(CASE)) return
    await step(name, async () => {
      const site = await start(world)
      const [context, page] = await open(site, [1440, 900])
      for (const one of [context, page]) one.setDefaultTimeout(60_000)
      if (deaf) await context.addInitScript(() => void delete (window as { BroadcastChannel?: unknown }).BroadcastChannel)
      try {
        await run(site, context, page)
      } catch (error) {
        for (const tab of context.pages()) console.log(`  ${tab.url()}: ${(await show(tab).catch(() => 'gone')).replace(/\s+/g, ' ').slice(0, 300)}`)
        throw error
      } finally {
        await context.close()
        await site.close()
      }
    }, limit)
  }

/** Four at a time, of all parts together. On GitHub's two cores a page of Safari's engine opens in 1 s alone, in 4 s as one of four, and in 24 s as one of twelve. */
let free = 4
const line: (() => void)[] = []
export async function inTurn(run: () => Promise<void>) {
  if (free > 0) free--
  else await new Promise<void>((go) => line.push(go))
  try {
    await run()
  } finally {
    const next = line.shift()
    if (next) next()
    else free++
  }
}
export const inTurns = (cases: (() => Promise<void>)[]) => Promise.all(cases.map(inTurn))

export const SESSION = '/app/acme/sessions/cs_docs'
const HERS = 'Only Sam knows this'
const DRAFT = 'Half a thought of Sam'
export const box = (page: Page) => page.locator('main textarea[data-composer]:not([inert] *)')
export const signIn = async (page: Page, who: 'Sam' | 'Bo') => {
  await page.getByRole('button', { name: `Continue as ${who}` }).click()
  await page.getByRole('button', { name: `${who} Example, Acme` }).waitFor()
}
export const show = (page: Page) => page.evaluate(() => `${document.title}\n${document.body.innerText}\n${Array.from(document.querySelectorAll('textarea'), ({ value }) => value).join('\n')}`)
const none = (what: string, all: string, ...words: string[]) => {
  for (const word of words) if (all.includes(word)) throw new Error(`"${word}" is in ${what}`)
}
export async function until(what: string, done: () => boolean | Promise<boolean>, ms = 15_000) {
  for (const end = Date.now() + ms; Date.now() < end; await new Promise((next) => setTimeout(next, 50))) if (await done()) return
  throw new Error(`never happened: ${what}`)
}

/** Everything this browser keeps for the site, as text. */
export const kept = (page: Page) =>
  page.evaluate(async () => {
    const files = await new Promise<string>((done) => {
      const open = indexedDB.open('nexus-drafts', 1)
      open.onupgradeneeded = () => void open.result.createObjectStore('files')
      open.onsuccess = () => {
        const all = open.result.transaction('files').objectStore('files').getAllKeys()
        all.onsuccess = () => (open.result.close(), done(JSON.stringify(all.result)))
      }
    })
    return [...Object.entries(localStorage), ...Object.entries(sessionStorage)].map((entry) => entry.join(' ').replace(/%([0-9A-F]{2})/g, (_, code: string) => String.fromCharCode(parseInt(code, 16)))).join('\n') + files
  })

/** A tab of Sam with a message of theirs in a session, and words that are not sent. */
async function samsTab(page: Page) {
  await page.goto(SESSION)
  if (await page.getByRole('button', { name: 'Continue as Sam' }).count()) await signIn(page, 'Sam')
  await page.getByText('It is now four steps.').waitFor()
  await box(page).fill(HERS)
  await box(page).press('Enter')
  await page.getByRole('log').getByText(HERS).first().waitFor()
  await box(page).fill(DRAFT)
  await until('the words are kept', async () => (await kept(page)).includes(DRAFT))
}

/** Sam's sign-in goes on the website's own page, and Bo signs in. */
export async function boComes(context: BrowserContext) {
  const page = await context.newPage()
  await page.goto('/app/sign-out')
  await page.goto('/app/acme')
  await signIn(page, 'Bo')
  return page
}

/** What the old tab gets from the relays from now on, up to its next document. */
function watch(page: Page) {
  const seen = { answers: [] as string[], loads: 0, shown: '' }
  page.on('response', (response) => {
    const { pathname } = new URL(response.url())
    if (!seen.loads && pathname.startsWith('/app/api/') && response.ok()) seen.answers.push(pathname)
  })
  page.on('framenavigated', (frame) => frame === page.mainFrame() && seen.loads++)
  return seen
}

export async function people(tools: Tools) {
  const each = eachOf(tools)

  /** Bo has the old tab now, with nothing of Sam in it. */
  async function isBos(old: Page) {
    await old.getByRole('button', { name: 'Bo Example, Acme' }).waitFor()
    await old.waitForTimeout(500)
    none('the old tab', await show(old), HERS, DRAFT)
  }

  await inTurns([
    () => each(
      'another person signed in: a call of the old tab is refused, and the tab starts over',
      async (_site, context, old) => {
        await samsTab(old)
        await boComes(context)
        const seen = watch(old)
        // The old document notes what it shows as it goes. A browser does not answer for a page that is on its way out.
        await old.evaluate(() => addEventListener('pagehide', () => sessionStorage.setItem('last-shown', `${document.title}\n${document.body.innerText}`)))
        await old.getByRole('tab', { name: 'Inbox' }).click()
        await until('a new document', () => seen.loads > 0)
        if (seen.answers.length) throw new Error(`the old tab was answered as Bo: ${seen.answers.join(', ')}`)
        await isBos(old)
        const last = await old.evaluate(() => sessionStorage.getItem('last-shown'))
        if (last === null) throw new Error('the old tab noted nothing')
        none('the old tab while it loads', last, HERS, DRAFT)
      },
      { deaf: true },
    ),
    () => each(
      'another person signed in: the live connection of the old tab is refused, and the tab starts over',
      async (site, context, old) => {
        await samsTab(old)
        await boComes(context)
        const seen = watch(old)
        const before = site.asked.length
        site.drop()
        await until('a new document', () => seen.loads > 0)
        // Bo's own tab connects again too, and that one may.
        const live = site.asked.slice(before).filter((one) => one === 'bo live').length
        if (live > 2) throw new Error(`${live} live connections as Bo`)
        await isBos(old)
      },
      { deaf: true },
    ),
    () => each('another person signed in: the old tab starts over by itself', async (_site, context, old) => {
      await samsTab(old)
      const seen = watch(old)
      await boComes(context)
      await until('a new document', () => seen.loads > 0, 3_000)
      await isBos(old)
    }),
    () => each('a page that Back brings from the browser’s memory starts over', async (_site, _context, page) => {
      await samsTab(page)
      const seen = watch(page)
      await page.evaluate(() => void dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true })))
      await until('a new document', () => seen.loads > 0, 3_000)
    }),
    () => each('a sign-in that only expired keeps the words, for that person alone', async (site, context, old) => {
      await samsTab(old)
      site.expire()
      await old.getByText('Your sign-in expired').waitFor()
      none('the tab', await show(old), HERS, DRAFT)
      const next = await context.newPage()
      await next.goto(SESSION)
      await signIn(next, 'Bo')
      await next.getByText('It is now four steps.').waitFor()
      none('the page of Bo', await show(next), HERS, DRAFT)
      if (!(await kept(next)).includes(DRAFT)) throw new Error('the words of Sam are gone')
      await next.goto('/app/sign-out')
      await next.goto(SESSION)
      await signIn(next, 'Sam')
      await until('the words are back', async () => (await box(next).inputValue()) === DRAFT)
    }),
    () => each('a sign-out reaches every tab, and takes what the browser kept', async (_site, context, one) => {
      await samsTab(one)
      const [two, beta] = [await context.newPage(), await context.newPage()]
      await two.goto('/app/acme')
      await box(two).fill(`${DRAFT} too`)
      await two.locator('main input[type=file]').setInputFiles({ name: 'sams-log.txt', mimeType: 'text/plain', buffer: Buffer.from('one line\n') })
      await beta.goto('/app/beta-labs')
      await box(beta).fill('Words of Sam in Beta')
      await until('it is all kept', async () => {
        const all = await kept(two)
        return [DRAFT, `${DRAFT} too`, 'Words of Sam in Beta', 'sams-log.txt'].every((word) => all.includes(word))
      })
      await two.evaluate(() => localStorage.setItem('nexus.of-the-website', 'stays'))
      // Typed at the last moment: it waits to be written.
      await two.evaluate(() => new Promise((next) => requestAnimationFrame(next)))
      await box(two).pressSequentially('!')
      await one.getByRole('button', { name: 'Sam Example, Acme' }).click()
      await one.getByRole('menuitem', { name: 'Sign out' }).click()
      await one.waitForURL(/\/app\/sign-in/)
      for (const tab of [two, beta]) {
        await tab.getByRole('heading', { name: 'Sign in to Nexus' }).waitFor()
        none('another tab', await show(tab), HERS, DRAFT, 'Words of Sam', 'sams-log')
      }
      await two.waitForTimeout(800)
      none('the browser', await kept(two), HERS, DRAFT, 'Words of Sam', 'sams-log', 'u_sam', 'cs_docs')
      if (!(await kept(two)).includes('stays')) throw new Error('something of the website went too')
      // A look at the tab does not open it again, and it writes nothing as it goes.
      await two.evaluate(() => void dispatchEvent(new Event('focus')))
      await two.evaluate(() => void document.dispatchEvent(new Event('visibilitychange')))
      await two.waitForTimeout(500)
      await two.getByRole('heading', { name: 'Sign in to Nexus' }).waitFor()
      await two.goto('/app/acme')
      await two.getByRole('button', { name: 'Continue as Sam' }).waitFor()
      none('the browser', await kept(two), DRAFT, 'Words of Sam', 'u_sam', 'cs_docs')
      await signIn(two, 'Sam')
      if (await box(two).inputValue()) throw new Error('the words came back')
      // The other tab goes on by itself with the same person.
      // The fake calls every organization Acme, so its address says which one it is.
      await beta.getByRole('button', { name: /^Sam Example, / }).waitFor()
      if (new URL(beta.url()).pathname !== '/app/beta-labs') throw new Error(`the other tab went to ${beta.url()}`)
    }),
    () => each('a sign-out on a page of the website takes what the browser kept, with no tab of the app open', async (_site, _context, page) => {
      await samsTab(page)
      await page.goto('/app/settings/account')
      if (!(await kept(page)).includes(DRAFT)) throw new Error('nothing was kept, so this proves nothing')
      await page.getByRole('button', { name: 'Sign out here' }).click()
      await page.waitForURL(/\/app\/sign-in/)
      none('the browser', await kept(page), HERS, DRAFT, 'u_sam', 'cs_docs')
    }),
    () => each('what breaks in the page is told without a word of the person, and not once they turned it off', async (_site, context, page) => {
      await samsTab(page)
      const sent: string[] = []
      page.on('request', (request) => request.url().includes('/v1/diagnostics/errors') && sent.push(request.postData() ?? ''))
      const fail = (line: number) =>
        page.evaluate(
          ([words, line]) => {
            const error = new TypeError(`${words} is not a function`)
            error.stack = `TypeError: ${error.message}\n    at ${words} (${location.origin}/app/gpui-bundle/assets/index-made.js:1:${line})`
            for (let time = 0; time < 20; time++) dispatchEvent(new ErrorEvent('error', { error, message: error.message }))
          },
          [HERS, line] as const,
        )
      await fail(1)
      await until('a report', () => sent.length > 0)
      none('the report', sent.join(), HERS, 'Sam', 'u_sam', 'cs_docs', 'acme', '127.0.0.1')
      const { errors } = JSON.parse(sent[0]!) as { errors: Record<string, unknown>[] }
      if (errors.length !== 1 || errors[0]!.component !== 'app.session' || errors[0]!.code !== 'type_error' || 'message' in errors[0]! || 'stack' in errors[0]!) throw new Error(sent[0])
      await fail(1)
      await page.waitForTimeout(3_000)
      if (sent.length !== 1) throw new Error('the same error was told twice')
      // The switch of the website's own Settings page.
      const settings = await context.newPage()
      await settings.goto('/app/settings/account')
      await settings.evaluate(() => localStorage.setItem('nexus.errorReports', '0'))
      await fail(2)
      await page.waitForTimeout(3_000)
      if (sent.length !== 1) throw new Error('an error was told although it is off')
    }),
    () => each('that the person uses the app is told once a minute, in fixed words, and not once they turned it off', async (_site, _context, page) => {
      await samsTab(page)
      const sent: string[] = []
      page.on('request', (request) => request.url().includes('/v1/diagnostics/heartbeat') && sent.push(request.postData() ?? ''))
      await page.evaluate(() => localStorage.setItem('nexus.errorReports', '0'))
      await page.reload()
      await box(page).waitFor()
      // Nobody did anything yet, and then it is off.
      await page.keyboard.press('Shift')
      await page.waitForTimeout(3_000)
      if (sent.length) throw new Error('it was told although it is off')
      await page.evaluate(() => localStorage.removeItem('nexus.errorReports'))
      await page.reload()
      await box(page).waitFor()
      await page.waitForTimeout(2_000)
      if (sent.length) throw new Error('it was told although nobody did anything')
      await page.keyboard.press('Shift')
      await until('a sign of use', () => sent.length > 0)
      const { surface, app, os, browser, browserVersion, appVersion, ...more } = JSON.parse(sent[0]!) as Record<string, string>
      if (surface !== 'code' || app !== 'web' || !os || !browser || !appVersion || Object.keys(more).length) throw new Error(sent[0])
      void browserVersion
      for (let time = 0; time < 5; time++) await page.keyboard.press('Shift')
      await page.waitForTimeout(3_000)
      if (sent.length !== 1) throw new Error('it was told twice in a minute')
    }),
  ])
}
