import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { onBrowser, opensHidden, SESSION, yes } from './browser'
import { engine, newcomer, saved, updateFeed } from './desk'
import type { Page } from 'playwright-core'
import { call, type Check, secondLaunch } from './lab'
import { openPanel } from './panel'

const open =
  (path: string): Check =>
  async ({ page }) => {
    await page.evaluate((to) => void (location.hash = to), path)
    await page.getByRole('heading', { level: 2 }).waitFor()
  }

/** The art behind the step comes in when its worker has the first frame. */
const drawn = async (page: Page) => {
  await page.locator('[data-world][data-rests] canvas:not(.opacity-0)').waitFor({ timeout: 20_000 })
  // It fades in, and the step comes to rest.
  await page.waitForTimeout(400)
  await page.waitForFunction(() => document.getAnimations().every((one) => one.playState !== 'running' || one.timeline !== document.timeline || one.effect?.getTiming().iterations === Infinity), undefined, { polling: 200, timeout: 20_000 })
}
/** One step of the first run. */
const step = (at: string, title: string, then: Check) => ({
  env: saved({ onboarding: at }),
  scene: (async (lab) => {
    await lab.page.getByRole('heading', { name: title }).waitFor()
    await then(lab)
    await drawn(lab.page)
  }) as Check,
})

const PLANS = 'Connect your subscriptions'
const START = 'Choose a project'
const silent = (app: Parameters<Check>[0]['app']) => app.evaluate(({ shell }) => void (shell.openExternal = () => Promise.resolve()))
const connectBoth: Check = async ({ app, page }) => {
  await silent(app)
  for (const plan of ['Claude', 'ChatGPT']) {
    await page.getByRole('button', { name: `Connect ${plan}` }).click()
    await page.getByRole('listitem', { name: plan }).getByRole('button', { name: `Add ${plan} account` }).waitFor()
  }
}

const reports: Check = async ({ page }) => {
  await page.evaluate(() => void (location.hash = '/settings?section=privacy'))
  await page.getByText('Send other error reports').scrollIntoViewIfNeeded()
}

export const pictures: Record<string, { size?: [number, number]; world?: string; env?: (home: string, base: string) => Promise<Record<string, string>>; scene: Check }> = {
  'sent-picture': {
    world: 'conversation',
    scene: async ({ page }) => {
      await page.evaluate(() => void (location.hash = '/session/cs_talk'))
      await page.getByRole('button', { name: 'Open header.png' }).click()
      await page.getByRole('dialog').getByText(/\d+ × \d+/).waitFor()
    },
  },
  browser: { scene: onBrowser(async () => {}) },
  'browser-start-narrow': {
    size: [900, 700],
    scene: onBrowser(async ({ page }) => {
      await page.keyboard.press('Control+Shift+B')
      await page.getByText('Open a page').waitFor()
    }, null),
  },
  'browser-news': { scene: onBrowser((lab) => opensHidden(lab), null) },
  'browser-news-open': {
    scene: onBrowser(async (lab) => {
      await opensHidden(lab)
      await lab.page.getByRole('button', { name: 'Show the side pane' }).click()
      await lab.page.getByRole('tab', { name: 'Browser', selected: true }).waitFor()
    }, null),
  },
  'browser-ask': {
    scene: onBrowser(async ({ page, fake, base }) => {
      void (await fake.agent(base)).tool(SESSION, 'browser_read')
      await page.getByRole('button', { name: 'Allow this tab' }).waitFor()
    }),
  },
  'browser-agent-menu': {
    scene: onBrowser(async ({ page, fake, base }) => {
      const agent = await fake.agent(base)
      const read = agent.tool(SESSION, 'browser_read')
      await yes(page, 'Always in this session')
      await read
      void agent.tool(SESSION, 'browser_type', { selector: '#pw', text: 'x' })
      await page.keyboard.press('Control+K')
    }, '/login'),
  },
  'browser-failed': {
    size: [900, 700],
    scene: onBrowser(async ({ page }) => {
      const field = page.getByRole('textbox', { name: 'Address', exact: true })
      await field.fill('localhost:48999')
      await field.press('Enter')
      await page.getByText('refused to connect').waitFor()
    }),
  },
  'ask-nexus': {
    world: 'ask',
    scene: async ({ app, page }) => {
      const panel = await openPanel(app)
      await panel.getByText('Hi Sam,').waitFor()
      await panel.evaluate((theme) => void (document.documentElement.dataset.theme = theme), await page.evaluate(() => document.documentElement.dataset.theme))
    },
  },
  'ask-nexus-chat': {
    world: 'ask',
    scene: async ({ app, page }) => {
      const panel = await openPanel(app)
      await panel.locator('textarea').fill('Say hello')
      await panel.locator('textarea').press('Enter')
      await panel.getByText('Tell me if you want the same change').waitFor()
      await panel.evaluate((theme) => void (document.documentElement.dataset.theme = theme), await page.evaluate(() => document.documentElement.dataset.theme))
    },
  },
  pill: {
    scene: onBrowser(async ({ app, page, fake, base }) => {
      const agent = await fake.agent(base)
      const read = agent.tool(SESSION, 'browser_read')
      await yes(page, 'Always in this session')
      await read
      await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.hide())
      void agent.tool(SESSION, 'browser_click', { selector: '#more' })
      await page.waitForTimeout(500)
    }),
  },
  'settings-app': { env: async (home, base) => ({ ...engine(base), ...(await updateFeed(home)) }), scene: open('/settings?section=computer') },
  'settings-app-narrow': { size: [900, 700], scene: open('/settings?section=computer&row=links') },
  // It writes the git settings of the test's own home.
  'settings-co-author': {
    scene: async (lab) => {
      await open('/settings?section=computer&row=co-author')(lab)
      const credit = lab.page.getByRole('switch', { name: 'Credit Nexus as co-author' })
      await credit.click()
      await lab.page.getByRole('switch', { name: 'Credit Nexus as co-author', checked: false }).waitFor()
      assert.match(await readFile(join(lab.home, '.gitconfig'), 'utf8'), /nexus-commit-trailer"\]\s+enabled = false/)
    },
  },
  'settings-look': {
    scene: async (lab) => {
      await open('/settings?section=appearance')(lab)
      await lab.page.getByRole('button', { name: 'Fine-tune' }).click()
      await lab.page.getByText('Amount', { exact: true }).scrollIntoViewIfNeeded()
    },
  },
  'settings-shortcuts': { scene: open('/settings?section=shortcuts') },
  'settings-list': { scene: open('/settings?section=account') },
  'settings-notifications': {
    scene: async (lab) => {
      await call(lab.page, 'app.desktop.setPrefs', { notify: { muted: ['cs_login'] } })
      await open('/settings?section=notifications&row=computer')(lab)
    },
  },
  'link-notes': {
    scene: async (lab) => {
      await secondLaunch(lab, 'nexus://new?prompt=Fix%20the%20header%20on%20small%20screens&repo=https://github.com/acme/website&agent=robot')
      await lab.page.getByText('This text came from a link.').waitFor()
    },
  },
  'link-install': {
    scene: async (lab) => {
      const [item] = (await call(lab.page, 'catalog.browse', { sort: 'installs', kind: 'setup' })).items
      await secondLaunch(lab, `nexus://install/${item!.handle}/${item!.slug}`)
      await lab.page.getByText('What will be added').waitFor()
    },
  },
  'update-ready': {
    env: async (home, base) => ({ ...engine(base), ...(await updateFeed(home)) }),
    scene: async ({ page }) => {
      await call(page, 'app.desktop.checkForUpdates')
      await page.getByText('Nexus 0.2.0 is ready').first().waitFor()
    },
  },
  'update-notes': {
    env: async (home, base) => ({ ...engine(base), ...(await updateFeed(home)) }),
    scene: async ({ page }) => {
      await call(page, 'app.desktop.checkForUpdates')
      await page.getByRole('button', { name: "What's new" }).first().dispatchEvent('click')
      await page.getByText('Faster lists').waitFor()
    },
  },
  feedback: {
    scene: async ({ page }) => {
      await page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name: /Sam/ }).click()
      await page.getByRole('menuitem', { name: 'Send feedback…' }).click()
      await page.getByRole('dialog').waitFor()
    },
  },
  'sign-in': { world: 'signed-out', env: newcomer, scene: async ({ page }) => page.getByRole('button', { name: /^(Sign in|Continue with Google)$/ }).waitFor().then(() => drawn(page)) },
  'sign-in-code': {
    world: 'sign-in-waits',
    env: newcomer,
    scene: async ({ app, page }) => {
      await app.evaluate(({ shell }) => void (shell.openExternal = () => Promise.resolve()))
      await page.getByRole('button', { name: /^(Sign in|Continue with Google)$/ }).click()
      await page.getByText('KBDT-4821').waitFor()
      await drawn(page)
    },
  },
  'sign-in-browser': {
    world: 'sign-in-browser',
    env: newcomer,
    scene: async ({ app, page }) => {
      await silent(app)
      await page.getByRole('button', { name: /^(Sign in|Continue with Google)$/ }).click()
      await page.getByRole('heading', { name: 'Finish in your browser' }).waitFor()
      await drawn(page)
    },
  },
  'sign-in-expired': {
    world: 'sign-in-waits',
    scene: async ({ app, page }) => {
      await app.evaluate(({ shell }) => void (shell.openExternal = () => Promise.resolve()))
      await page.getByRole('button', { name: /^(Sign in|Continue with Google)$/ }).click()
      await page.getByRole('heading', { name: 'This code expired' }).waitFor({ timeout: 20_000 })
      await drawn(page)
    },
  },
  'no-organization': { world: 'no-org', size: [900, 700], scene: async ({ page }) => page.getByRole('heading', { name: "You're not in an organization yet" }).waitFor().then(() => drawn(page)) },
  'sign-in-key': {
    world: 'signed-out',
    size: [900, 700],
    scene: async ({ page }) => {
      await page.getByRole('button', { name: 'Use an API key' }).click()
      await page.getByRole('textbox', { name: 'API key' }).fill('not-a-key-that-works')
      await page.getByRole('button', { name: 'Sign in' }).click()
      await page.getByRole('alert').waitFor()
      await drawn(page)
    },
  },
  'sign-in-offline': {
    world: 'signed-out',
    env: newcomer,
    scene: async ({ page }) => {
      await page.context().setOffline(true)
      await page.getByText("You're offline.", { exact: false }).waitFor()
      await drawn(page)
    },
  },
  'sign-in-small': { world: 'signed-out', env: newcomer, size: [720, 480], scene: async ({ page }) => page.getByRole('button', { name: /^(Sign in|Continue with Google)$/ }).waitFor().then(() => drawn(page)) },
  'first-run-welcome': { world: 'newcomer', env: newcomer, scene: async ({ page }) => page.getByRole('button', { name: 'Continue without an account' }).waitFor().then(() => drawn(page)) },
  'first-run-plans': { ...step('plan', PLANS, ({ page }) => page.getByRole('button', { name: 'Connect Claude' }).waitFor()), world: 'first-day' },
  'first-run-plans-code': { ...step('plan', PLANS, async ({ app, page }) => (await silent(app), await page.getByRole('button', { name: 'Connect ChatGPT' }).click(), await page.getByText('ABCD-1234').waitFor())), world: 'plans-none' },
  'first-run-plans-by-copy': {
    ...step('plan', PLANS, async ({ page }) => (await page.getByRole('button', { name: 'Connect Claude' }).click(), await page.getByRole('button', { name: 'I copied the token' }).waitFor())),
    world: 'first-day',
    env: async (home: string, base: string) => ({ ...(await saved({ onboarding: 'plan' })(home, base)), NEXUS_ELECTRON_NO_TERMINAL: '1' }),
  },
  'first-run-plans-connected': { ...step('plan', PLANS, connectBoth), world: 'first-day' },
  'first-run-plans-offline': { ...step('plan', PLANS, async ({ page }) => (await page.context().setOffline(true), await page.getByText('You can do this later', { exact: false }).waitFor())), world: 'down' },
  'first-run-plans-alone': {
    world: 'newcomer',
    env: newcomer,
    scene: async ({ page }) => (await page.getByRole('button', { name: 'Continue without an account' }).click(), await page.getByRole('button', { name: 'Connect ChatGPT' }).waitFor(), await drawn(page)),
  },
  'first-run-plans-small': { ...step('plan', PLANS, connectBoth), world: 'first-day', size: [720, 480] },
  'first-run-github': { ...step('github', 'Connect GitHub', async () => {}), world: 'first-day' },
  'first-run-github-done': {
    ...step('github', 'Connect GitHub', async ({ app, page, base }) => {
      await silent(app)
      await page.getByRole('button', { name: 'Connect GitHub' }).click()
      await fetch(`${base}/test/github`, { method: 'POST' })
      await page.getByRole('heading', { name: 'GitHub is connected' }).waitFor()
    }),
    world: 'first-day',
  },
  'first-run-start': step('project', START, ({ page }) => page.locator('input:checked').waitFor({ state: 'attached' })),
  'first-run-start-first': { ...step('project', START, ({ page }) => page.getByText('acme/website').waitFor()), world: 'empty' },
  'first-run-start-small': { ...step('project', START, ({ page }) => page.locator('input:checked').waitFor({ state: 'attached' })), size: [720, 480] },
  // In a browser this section has one switch.
  'privacy-reports': { scene: reports },
  'privacy-reports-locked': { scene: reports, world: 'settings-locked' },
  'privacy-reports-small': { scene: reports, size: [390, 780] },
}
