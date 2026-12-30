import { join } from 'node:path'
import type { BrowserContext, Page } from 'playwright-core'
import { eachOf, inTurns } from './people'
import type { Site } from './server'

// The first run on the website (docs/WEB.md, `fresh`): for somebody who has just signed up, once on all their devices. A
// part of `site:check`. `SHOTS=1`: pictures of it, in out/site-shots.

const out = join(import.meta.dirname, '../../out/site-shots')
const card = (page: Page, name: string) => page.getByRole('heading', { name }).waitFor()
const home = (page: Page) => page.getByRole('button', { name: 'Sam Example, Acme' }).waitFor()
const comes = async (page: Page, path = '/app/acme') => {
  await page.goto(path)
  await page.getByRole('button', { name: 'Continue as Sam' }).click()
}
/** The press that ends it. The server hears of it once, and a reload before that would begin it again elsewhere. */
async function ends(page: Page, button: string) {
  await Promise.all([page.waitForResponse((answer) => answer.url().endsWith('/agent/intro/seen')), page.getByRole('button', { name: button }).click()])
  await home(page)
}
/** The app is open, and no card was in between. */
async function opens(page: Page, go: () => Promise<unknown>) {
  await go()
  await home(page)
  // The app is never drawn with the first run. What waited for the answer still fades over it for a moment.
  await page.locator('[data-stage-mark]').waitFor({ state: 'detached' })
}
async function picture(page: Page, name: string) {
  if (!process.env.SHOTS) return
  for (const theme of ['dark', 'light'] as const)
    for (const [size, width, height] of [['', 1280, 800], ['-phone', 390, 780]] as const) {
      await page.emulateMedia({ colorScheme: theme, reducedMotion: 'reduce' })
      await page.setViewportSize({ width, height })
      await page.waitForTimeout(900)
      await page.screenshot({ path: join(out, `first-${name}${size}.${theme}.png`) })
    }
  await page.setViewportSize({ width: 1440, height: 900 })
}

export async function first(tools: Parameters<typeof eachOf>[0]) {
  const each = eachOf(tools)
  const fresh = (name: string, run: (site: Site, context: BrowserContext, page: Page) => Promise<void>, world = 'signed-up') =>
    each(name, (site, context, page) => ((site.fresh = true), run(site, context, page)), { world })
  /** The same person at another browser. */
  const elsewhere = async (site: Site, context: BrowserContext, run: (page: Page) => Promise<void>) => {
    const [other, page] = await tools.open(site, [1440, 900])
    await other.addCookies(await context.cookies())
    await run(page).finally(() => other.close())
  }

  await inTurns([
    () => fresh('first run: a new person gets it, keeps their place, and ends in a session with Nexus', async (site, context, page) => {
      await comes(page)
      await card(page, 'Connect your subscriptions')
      await page.getByRole('button', { name: 'Connect ChatGPT' }).waitFor()
      await picture(page, 'plans')
      await page.getByRole('button', { name: 'Continue', exact: true }).click()
      await card(page, 'Connect GitHub')
      await picture(page, 'github')
      await page.reload()
      await card(page, 'Connect GitHub')
      await page.getByRole('button', { name: 'Skip' }).click()
      await card(page, 'Connect your work')
      await page.getByRole('button', { name: 'Connect Slack' }).waitFor()
      await picture(page, 'work')
      await ends(page, 'Continue')
      // They connected nothing, so Nexus says what it can read and gives them something to do.
      await page.getByRole('button', { name: 'Start with an idea' }).waitFor()
      await picture(page, 'bare')
      await opens(page, () => page.reload())
      await elsewhere(site, context, (other) => opens(other, () => other.goto('/app/acme')))
    }),
    () => fresh('first run: with their work connected, Nexus offers tasks, and the one they press starts once', async (site, _context, page) => {
      await comes(page)
      await card(page, 'Connect your subscriptions')
      await page.getByRole('button', { name: 'Set up later' }).click()
      await page.getByRole('button', { name: /^Start: Get the login fix/ }).waitFor()
      await picture(page, 'offers')
      const sent = () => site.asked.filter((one) => / POST .*\/agent\/ask/.test(one)).length
      const before = sent()
      await page.getByRole('button', { name: /^Start: Get the login fix/ }).click()
      await page.getByText('I will tell you here when it is done').waitFor()
      if (sent() !== before + 1) throw new Error(`it was sent ${sent() - before} times: ${site.asked.filter((one) => one.includes('/agent/')).join(', ')}`)
    }, 'first-chat'),
    () => fresh('first run: "Set up later" ends it on every device', async (site, context, page) => {
      await comes(page)
      await card(page, 'Connect your subscriptions')
      await ends(page, 'Set up later')
      await elsewhere(site, context, (other) => opens(other, () => other.goto('/app/acme')))
    }),
    () => fresh('first run: a slow answer about plans does not take their step away', async (_site, _context, page) => {
      let answer = () => {}
      const held = new Promise<void>((resolve) => (answer = resolve))
      await page.route(/\/v1\/plan-logins(\?|$)/, (route) => held.then(() => route.continue()))
      await comes(page)
      await card(page, 'Connect your subscriptions')
      answer()
      await page.getByRole('button', { name: 'Connect ChatGPT' }).waitFor()
    }),
    () => fresh('first run: a link to a page opens that page', async (_site, _context, page) => {
      await opens(page, () => comes(page, '/app/acme/settings/preferences'))
      await page.waitForTimeout(1_000)
      if (await page.locator('[data-stage-mark]').count()) throw new Error('the first run is there')
    }),
    () => fresh('first run: somebody with sessions does not get it', (_site, _context, page) => opens(page, () => comes(page)), 'nexus'),
    () => each('first run: an account that is not new asks nothing', async (site, _context, page) => {
      await opens(page, () => comes(page))
      if (site.asked.some((one) => one.endsWith('/agent/intro'))) throw new Error('it asked')
    }, { world: 'signed-up' }),
    () => fresh('first run: without an answer of Nexus the app opens', async (_site, _context, page) => {
      await page.route(/\/agent\/intro$/, () => {})
      await opens(page, () => comes(page))
    }),
  ])
}
