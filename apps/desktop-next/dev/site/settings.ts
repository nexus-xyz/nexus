import { mkdir } from 'node:fs/promises'
import { join } from 'node:path'
import type { BrowserContext, Page } from 'playwright-core'
import { box, eachOf, inTurn, inTurns, kept, show, signIn } from './people'
import type { Site } from './server'

// Settings in a browser on the website (docs/WEB.md, "Settings"): every page of the list opens in the app, at an address
// that a reload and a link open again, and only what is the website's opens a tab. A part of `site:check`.
// `SHOTS=1`: pictures of each page too (light, dark, phone), in out/site-shots/settings.

const is = (what: string, found: unknown, wanted: unknown) => {
  if (JSON.stringify(found) !== JSON.stringify(wanted)) throw new Error(`${what}: ${JSON.stringify(found)}, not ${JSON.stringify(wanted)}`)
}
const out = join(import.meta.dirname, '../../out/site-shots/settings')
const path = (page: Page) => page.url().replace(/^https?:\/\/[^/]+/, '')
const nav = (page: Page) => page.getByRole('navigation', { name: 'Settings' })
/** The page is drawn: it has rows, and none of them waits. */
async function drawn(page: Page) {
  await page.locator('main h2').first().waitFor()
  await page.waitForFunction(() => !document.querySelector('main [aria-busy="true"]'), undefined, { timeout: 15_000 }).catch(() => console.log(`  still waits: ${path(page)}`))
}

/** Addresses of the website that people have in links and emails, and what they open now. */
const OLD: readonly (readonly [string, string])[] = [
  ['/settings/preferences#theme', '/settings/preferences#theme'],
  ['/settings/preferences#error-reports', '/settings/privacy#error-reports'],
  ['/settings/data', '/settings/general#sharing'],
  ['/settings/data#retention-days', '/settings/general#retention'],
  ['/members', '/settings/members'],
  ['/settings/teams', '/settings/teams'],
  ['/repositories', '/settings/repositories'],
  ['/usage/breakdown', '/usage'],
  ['/usage/coding-agents', '/usage/coding-agents'],
  ['/settings/budgets', '/settings/budgets'],
  ['/skills', '/skills'],
  ['/models/providers', '/models/providers'],
  ['/settings/cloud-policy', '/settings/cloud-policy'],
  ['/settings/assistant#personality', '/settings/assistant#personality'],
  ['/settings/assistant/meetings', '/settings/assistant/meetings'],
  ['/settings/general#cloud-egress', '/settings/cloud-policy#network'],
]

const LISTS = ['/settings/preferences', '/settings/general'] as const
/** `lists`: the person's own, the organization's, or both. */
export async function everyPage(page: Page, base: string, who: string, lists: readonly string[] = LISTS) {
  const refused: string[] = []
  page.on('response', (answer) => answer.status() >= 400 && refused.push(`${answer.status()} ${path(page)} ${answer.request().method()} ${new URL(answer.url()).pathname.replace(/^.*\/gateway\/[^/]+/, '')}`))
  // The page itself says that it asked for a tab, in the click. How long the tab takes to come is the browser's: on a busy
  // computer Safari's engine needs seconds for one.
  await page.addInitScript(() => {
    const { open } = window
    const asked = window as unknown as { tabsAsked: number }
    asked.tabsAsked = 0
    window.open = (...how) => (asked.tabsAsked++, open.apply(window, how))
  })
  const tabsAsked = () => page.evaluate(() => (window as unknown as { tabsAsked: number }).tabsAsked)
  const seen: string[] = []
  const see = async () => {
    await drawn(page)
    if (!page.url().includes(base)) throw new Error(`left for ${page.url()}`)
    seen.push(path(page).slice(base.length))
    if (process.env.SHOTS) await page.screenshot({ path: join(out, `${who}-${seen.at(-1)!.replace(/\W+/g, '-').slice(1)}.png`) })
  }
  for (const list of lists) {
    await page.goto(`${base}${list}`)
    await drawn(page)
    const rows = nav(page).getByRole('button')
    for (let at = 0; at < (await rows.count()); at++) {
      const before = page.url()
      const asked = await tabsAsked()
      const comes = page.context().waitForEvent('page').catch(() => undefined)
      await rows.nth(at).click()
      // A page of the website opens a tab, and a page of the app changes the address.
      const tab = (await tabsAsked()) > asked ? await comes : undefined
      if (!tab) await page.waitForURL((url) => url.href !== before, { timeout: 3_000 }).catch(() => {})
      // The page before it takes a moment to go.
      await page.waitForTimeout(500)
      if (tab) {
        seen.push(`↗ ${path(tab).slice(base.length)}`)
        await tab.close()
        continue
      }
      await see()
      // The tabs of the pages only (`data-over`). A page has tabs of its own too, such as All and Changed, which come and go.
      const tabs = page.locator('main [data-over] [role=tab]:not(:has(svg))')
      for (let one = 1; one < (await tabs.count()); one++) {
        await tabs.nth(one).click()
        await see()
      }
    }
  }
  console.log(`  ${who}: ${[...new Set(seen)].join('  ')}`)
  if (refused.length) console.log(`  ${who}, refused:\n    ${[...new Set(refused)].join('\n    ')}`)
  return seen
}

/** They open some thirty pages each, and a busy computer takes seconds for one. */
const SLOW = { limit: 240_000 }

export async function settings(tools: Parameters<typeof eachOf>[0]) {
  await mkdir(out, { recursive: true })
  const each = eachOf(tools)
  const opened = async (page: Page, org: string) => {
    await page.goto('/app/acme')
    await signIn(page, 'Sam')
    if (org !== 'acme') await page.goto(`/app/${org}`)
    await box(page).waitFor()
    await page.goto(`/app/${org}/settings/preferences`)
    await nav(page).waitFor()
  }
  const found: Record<string, string[]> = {}
  const theirs = (org: string, who: string, list: string) => async (_site: Site, context: BrowserContext, page: Page) => {
    await opened(page, org)
    const here = (await everyPage(page, `/app/${org}`, who, [list])).filter((one) => !one.startsWith('↗'))
    found[who] = [...new Set([...(found[who] ?? []), ...here])]
    is('tabs that stayed open', context.pages().length, 1)
    // What only an admin may see, a member does not. Models by provider and the audit log are for all, as on the website.
    if (who === 'member') is('pages of an admin', here.filter((one) => /\/overview|\/settings\/providers/.test(one)), [])
  }
  /** Each address opens the same page when it is loaded. In parts, since a case has 90 seconds. */
  const PARTS = 3
  const loaded = (org: string, who: string, part: number) => async (_site: Site, _context: BrowserContext, page: Page) => {
    const all = found[who]
    if (!all?.length) throw new Error('the walk by clicks comes first')
    await opened(page, org)
    for (const at of all.filter((_, index) => index % PARTS === part)) {
      await page.goto(`/app/${org}${at}`)
      await drawn(page)
      is('the address after a reload', path(page), `/app/${org}${at}`)
      if (!process.env.SHOTS) continue
      const name = at.replace(/\W+/g, '-').slice(1)
      await page.emulateMedia({ colorScheme: 'dark' })
      await page.screenshot({ path: join(out, `${who}-${name}-dark.png`) })
      await page.emulateMedia({ colorScheme: 'light' })
      await page.setViewportSize({ width: 390, height: 844 })
      // The list at the side closes over the page.
      await page.waitForTimeout(400)
      await page.screenshot({ path: join(out, `${who}-${name}-phone.png`) })
      await page.setViewportSize({ width: 1440, height: 900 })
    }
  }
  // The walk by clicks finds the addresses that are loaded after it.
  const both = async (org: string, who: string, name: string) => {
    await Promise.all(LISTS.map((list) => inTurn(() => each(`${name}, ${list === LISTS[0] ? 'their own' : 'the organization’s'}`, theirs(org, who, list), SLOW))))
    await inTurns([0, 1, 2].map((part) => () => each(`settings: each address opens its page again, ${who}, part ${part + 1}`, loaded(org, who, part), SLOW)))
  }
  const walks = [both('acme', 'owner', 'settings: an owner opens every page in the app'), both('beta-labs', 'member', 'settings: a member opens every page they have in the app')]
  await inTurns([
    () => each('settings: old addresses open the same thing', async (_site, _context, page) => {
      await opened(page, 'acme')
      for (const [from, to] of OLD) {
        // The page before can still be moving to its new address: Safari's engine then lets this one go.
        await page.goto(`/app/acme${from}`).catch((error: Error) => {
          if (!/interrupted by another navigation/.test(error.message)) throw error
          return page.goto(`/app/acme${from}`)
        })
        await page.waitForURL((url) => url.pathname + url.search + url.hash === `/app/acme${to}`, { timeout: 8_000 }).catch(() => is(from, path(page), `/app/acme${to}`))
      }
    }),
    () => each('settings: what is the website’s opens a tab, and this one keeps its place', async (_site, context, page) => {
      await opened(page, 'acme')
      await page.goto('/app/acme/usage')
      const billing = context.waitForEvent('page')
      await page.getByRole('tab', { name: 'Billing' }).click()
      is('the tab', path(await billing), '/app/acme/settings/billing')
      is('this tab', path(page), '/app/acme/usage')
    }),
    () => each('settings: push in this browser is a switch on the page, also from its old address', async (_site, _context, page) => {
      await opened(page, 'acme')
      await page.goto('/app/acme/settings/preferences#web-push')
      const push = page.getByRole('switch', { name: 'Push in this browser' })
      await push.waitFor()
      if (!process.env.SHOTS) return
      await mkdir(out, { recursive: true })
      for (const colorScheme of ['light', 'dark'] as const) {
        await page.emulateMedia({ colorScheme })
        await push.scrollIntoViewIfNeeded()
        await page.waitForTimeout(400)
        await page.screenshot({ path: join(out, `push-${colorScheme}.png`) })
      }
    }),
    () => each('settings: empty skills only offers imports the browser can do', async (_site, _context, page) => {
      await opened(page, 'acme')
      await page.route('**/v1/skills', (route) => route.fulfill({ json: { skills: [] } }))
      await page.goto('/app/acme/skills')
      await page.getByText('No skills yet').waitFor()
      await page.getByRole('button', { name: 'Import a file…' }).waitFor()
      if (process.env.SHOTS) {
        for (const width of [1280, 390]) {
          await page.setViewportSize({ width, height: 844 })
          for (const colorScheme of ['light', 'dark'] as const) {
            await page.emulateMedia({ colorScheme })
            await page.screenshot({ path: join(out, `skills-${width}-${colorScheme}.png`), animations: 'disabled' })
          }
        }
      }
      is('desktop import', await page.getByRole('button', { name: 'Import settings' }).count(), 0)
    }),
    () => each('settings: a link to one skill and to one repository opens it, and Back leaves the list', async (_site, _context, page) => {
      await opened(page, 'acme')
      for (const [address, one, list] of [['/skills#skl_1', 'release-notes', 'Your skills'], ['/settings/repositories#acme%2Fwebsite', 'acme/website', 'Repositories']] as const) {
        await page.goto(`/app/acme${address}`)
        await page.getByRole('heading', { name: one }).waitFor()
        await page.locator('main').getByRole('button', { name: list, exact: true }).click()
        await page.getByRole('heading', { name: one }).waitFor({ state: 'detached' })
      }
    }),
    () => each('settings: the Dark theme is shown dark on a light page', async (_site, _context, page) => {
      await opened(page, 'acme')
      const behind = (name: string) => page.locator('main').getByRole('radio', { name }).locator('.bg-background').first().evaluate((one) => getComputedStyle(one).backgroundColor)
      if ((await behind('Light')) === (await behind('Dark'))) throw new Error('the two pictures have the same colour')
    }),
    () => each('New session says that the credits ran out, and the terms are in the menu', async (_site, _context, page) => {
      await page.goto('/app/acme')
      await signIn(page, 'Sam')
      await page.getByRole('main').getByRole('alert').getByRole('button', { name: 'Buy credits' }).waitFor()
      await page.getByRole('button', { name: 'Sam Example, Acme' }).click()
      await page.getByRole('menuitem', { name: 'More on Nexus' }).press('ArrowRight')
      await page.getByRole('menuitem', { name: 'Privacy policy' }).waitFor()
      await page.getByRole('menuitem', { name: 'Customer terms' }).waitFor()
      if (process.env.SHOTS) await page.screenshot({ path: join(out, 'home-unpaid.png') })
    }, { world: 'unpaid' }),
    () => each('settings: personal plans wait and retry before showing where plans connect', async (_site, _context, page) => {
      await opened(page, 'acme')
      let release!: () => void
      const wait = new Promise<void>((resolve) => { release = resolve })
      await page.route('**/v1/plan-logins', async (route) => {
        await wait
        await route.fulfill({ status: 400, json: { error: { message: 'Unavailable' } } })
      })
      await page.goto('/app/acme/settings/subscriptions')
      const plans = page.getByRole('region', { name: 'Your plans' })
      await plans.waitFor()
      const picture = async (state: string) => {
        if (!process.env.SHOTS) return
        for (const width of [1280, 390]) {
          await page.setViewportSize({ width, height: 844 })
          for (const colorScheme of ['light', 'dark'] as const) {
            await page.emulateMedia({ colorScheme })
            await page.screenshot({ path: join(out, `plans-read-${state}-${width}-${colorScheme}.png`) })
          }
        }
      }
      const empty = plans.getByText('Plans connect in the desktop app for now')
      const early = await empty.count()
      await picture('waiting')
      release()
      const retry = plans.getByRole('button', { name: 'Try again' })
      await retry.waitFor()
      await picture('failed')
      is('no empty state during loading', early, 0)
      await page.unroute('**/v1/plan-logins')
      await retry.click()
      await empty.waitFor()
    }),
    () => each('settings: a server without plan logins says where plans connect for now', async (_site, _context, page) => {
      await opened(page, 'acme')
      await page.goto('/app/acme/settings/subscriptions')
      const plans = page.getByRole('region', { name: 'Your plans' })
      await plans.getByText('Plans connect in the desktop app for now').waitFor()
      await plans.getByText("Cloud sessions run on your organization's key.").waitFor()
      if (!process.env.SHOTS) return
      await drawn(page)
      for (const colorScheme of ['light', 'dark'] as const) {
        await page.emulateMedia({ colorScheme })
        await page.screenshot({ path: join(out, `plans-for-now-${colorScheme}.png`) })
      }
    }),
    () => each('settings: a person connects both plans on the website', async (_site, _context, page) => {
      const TOKEN = `sk-ant-oat01-${'made-up'.repeat(6)}`
      await opened(page, 'acme')
      await page.goto('/app/acme/settings/subscriptions')
      const plans = page.getByRole('region', { name: 'Your plans' })
      const picture = async (name: string) => {
        if (!process.env.SHOTS) return
        for (const colorScheme of ['light', 'dark'] as const) {
          await page.emulateMedia({ colorScheme })
          await page.screenshot({ path: join(out, `plans-${name}-${colorScheme}.png`) })
        }
      }
      await plans.getByRole('button', { name: 'Connect Claude' }).waitFor()
      await drawn(page)
      await picture('none')
      await plans.getByRole('button', { name: 'Connect Claude' }).click()
      const field = plans.getByLabel("Claude's token")
      await field.fill('not a token')
      await field.press('Enter')
      await plans.getByText(/isn't a token from/).waitFor()
      await field.fill(TOKEN)
      await picture('claude')
      await plans.getByRole('button', { name: 'Connect', exact: true }).click()
      await plans.getByText('Cloud only').first().waitFor()
      await plans.getByRole('button', { name: 'Connect ChatGPT' }).click()
      await plans.getByRole('status', { name: 'Code' }).waitFor()
      await picture('chatgpt')
      await plans.getByText('ana@acme.com').waitFor()
      await picture('both')
      const all = `${await show(page)}\n${await kept(page)}`
      if (all.includes('made-up')) throw new Error('the token is still in the page or in the browser')
      await page.reload()
      await plans.getByText('ana@acme.com').waitFor()
      is('accounts after a reload', await plans.getByText('Cloud only').count(), 2)
    }, { world: 'cloud-plan' }),
    () => each('settings: a connection that is done is said, once', async (_site, _context, page) => {
      await opened(page, 'acme')
      await page.goto('/app/acme/settings/connectors?open=linear&notice=Connected+Linear%3A+Acme.')
      await page.getByText('Connected Linear: Acme.').waitFor()
      await page.waitForURL((url) => url.search === '')
    }),
    () => each('settings: another organization opens at the same page', async (_site, _context, page) => {
      await opened(page, 'acme')
      await page.goto('/app/acme/usage')
      await drawn(page)
      await page.getByRole('button', { name: 'Switch organization' }).click()
      await page.getByRole('menuitemcheckbox', { name: /Beta/ }).click()
      await page.waitForURL('**/app/beta-labs/usage')
    }),
    () => each('an artifact that is not theirs says so', async (_site, _context, page) => {
      await opened(page, 'acme')
      await page.goto('/app/acme/library?open=chs_somebody')
      await page.getByText("This artifact isn't here").waitFor()
      await page.getByRole('button', { name: 'See your artifacts' }).click()
      await page.waitForURL((url) => url.pathname === '/app/acme/library' && !url.searchParams.has('open'))
    }),
  ])
  await Promise.all(walks)
}
