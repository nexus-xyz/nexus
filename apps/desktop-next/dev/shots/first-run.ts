import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The fake page has folders and agents as the app does. The app's own states are in dev/desktop/scenes.ts.

/** The place behind the step is drawn, and stands still. */
export const still = (page: Page) => page.locator('[data-world][data-rests] canvas:not(.opacity-0)').waitFor()
const title = (page: Page, name: string) => page.getByRole('heading', { name }).waitFor()

const STEPS = ['plan', 'github', 'work']
/** The person's menu opens the steps, then go to the one that is asked for. */
export const at = async (page: Page, step: string, name: string) => {
  await page.evaluate('window.open = () => null')
  const sidebar = page.getByRole('button', { name: 'Show sidebar' })
  const person = page.getByRole('button', { name: /Sam/ })
  await sidebar.or(person).first().waitFor()
  if (await sidebar.isVisible()) await sidebar.click()
  await person.click()
  await page.getByRole('menuitem', { name: 'Set up Nexus' }).click()
  await title(page, 'Connect your subscriptions')
  for (const next of ['GitHub', 'Connect your work'].slice(0, STEPS.indexOf(step))) {
    await page.getByRole('button', { name: next === 'GitHub' ? 'Continue' : 'Skip', exact: true }).click()
    await page.getByRole('heading', { name: new RegExp(next) }).waitFor()
  }
  await title(page, name)
  await still(page)
}
const plans = (page: Page) => at(page, 'plan', 'Connect your subscriptions')
const connected = async (page: Page) => {
  await plans(page)
  for (const plan of ['Claude', 'ChatGPT']) {
    await page.getByRole('button', { name: `Connect ${plan}` }).click()
    await page.getByRole('listitem', { name: plan }).getByRole('button', { name: `Add ${plan} account` }).waitFor()
  }
  // What a plan is called is read whole, beside every button.
  const cut = await page.getByRole('list', { name: 'Your subscriptions' }).evaluate((list) => Array.from(list.querySelectorAll('.truncate')).filter((one) => one.scrollWidth > one.clientWidth).map((one) => one.textContent))
  if (cut.length) throw new Error(`Cut: ${cut.join('; ')}`)
  await still(page)
}
/** The steps begin in the person's menu, which a small window has elsewhere: it gets small after that. */
const sized = async (page: Page, width: number, height: number) => (await page.setViewportSize({ width, height }), await still(page))
/** Each place says where it is connected, and its mark went up beside the Nexus mark. */
const worked = async (page: Page, places: readonly string[]) => {
  await at(page, 'work', 'Connect your work')
  for (const place of places) {
    await page.getByRole('button', { name: `Connect ${place}` }).click()
    await page.getByRole('listitem', { name: place }).getByText(/^Connected (as|to) /).waitFor()
    await page.locator(`[data-joined="${place.toLowerCase()}"]`).waitFor()
  }
  await still(page)
}
/** As the person picks repositories on GitHub. */
export const pickOnGithub = (page: Page) => page.evaluate(() => fetch(`/w/${new URLSearchParams(location.search).get('world') ?? 'default'}@${sessionStorage.getItem('nexus.tab')}/test/github`, { method: 'POST' }))

/** The last step leads into the session. */
const ends = async (page: Page) => {
  await at(page, 'work', 'Connect your work')
  await page.getByRole('button', { name: 'Continue' }).click()
  await page.getByText('Hi Sam, I’m Nexus.').waitFor()
}
/** The task that needs no code has its result at once. */
const resulted = async (page: Page) => (await offered(page), await page.getByRole('button', { name: /^Start: Prepare your launch review/ }).click(), await page.getByText('Here is the brief for Thursday').waitFor())
const offered = async (page: Page) => (await ends(page), await page.getByRole('button', { name: /^Start: Prepare your launch review/ }).waitFor())

function workError(recover: boolean) {
  return {
    world: 'first-day',
    refused: '500',
    run: async (page: Page) => {
      let down = true
      await page.route('**/v1/connectors', (route) => down ? route.fulfill({ status: 500, json: { error: { message: 'Try later.' } } }) : route.continue())
      await at(page, 'work', 'Connect your work')
      await page.getByText(/Couldn't read your connectors/).waitFor()
      const retry = page.getByRole('button', { name: 'Try again' })
      await retry.waitFor()
      await page.getByRole('button', { name: 'Skip' }).waitFor()
      if (!recover) return
      down = false
      await retry.click()
      await page.getByRole('button', { name: 'Connect Slack' }).waitFor()
      await page.getByRole('button', { name: 'Continue' }).waitFor()
    },
  }
}

function leavePlan(allowed: boolean) {
  return {
    world: 'first-day',
    run: async (page: Page) => {
      if (!allowed) {
        await page.route('**/v1/agents/access', (route) => route.fulfill({ json: { agentSubscriptions: false, agents: [] } }))
        await page.reload()
      }
      await plans(page)
      if (allowed) await page.getByRole('button', { name: 'Connect ChatGPT' }).waitFor()
      else await page.getByText(/doesn't allow personal subscriptions/).waitFor()
      await page.getByRole('button', { name: 'Continue', exact: true }).press('Enter')
      await title(page, 'Connect GitHub')
      await page.getByRole('button', { name: 'Set up later' }).click()
      const sidebar = page.getByRole('button', { name: 'Show sidebar' })
      const left = page.getByRole('region', { name: 'Finish setup' })
      await sidebar.or(left).first().waitFor()
      if (await sidebar.isVisible()) await sidebar.click()
      await left.getByText('Connect GitHub').waitFor()
      if ((await left.getByText('Connect your subscriptions').isVisible()) !== allowed) throw new Error('Only offer unfinished subscriptions when available')
    },
  }
}

export default {
  'plan-later': leavePlan(true),
  'plan-unavailable': leavePlan(false),
  'work-failed': workError(false),
  'work-retry': workError(true),
  'sign-in': { world: 'signed-out', refused: '401', run: async (page) => (await title(page, 'Sign in to Nexus'), await still(page)) },
  'sign-in-phone': { world: 'signed-out', refused: '401', size: [390, 780], run: async (page) => (await title(page, 'Sign in to Nexus'), await still(page)) },
  plans: { world: 'first-day', run: async (page) => (await plans(page), await page.getByRole('button', { name: 'Connect ChatGPT' }).waitFor()) },
  code: {
    world: 'plans-none',
    run: async (page) => {
      await plans(page)
      await page.getByRole('button', { name: 'Connect ChatGPT' }).click()
      await page.getByText('ABCD-1234').waitFor()
      if (await page.getByRole('button', { name: 'Skip' }).count()) throw new Error('Only Continue should advance subscriptions')
    },
  },
  // A small laptop's window: the whole card with its code fits, so nothing scrolls.
  'code-short': {
    world: 'plans-none',
    size: [1280, 700],
    run: async (page) => {
      await plans(page)
      await page.getByRole('button', { name: 'Connect ChatGPT' }).click()
      await page.getByText('ABCD-1234').waitFor()
      await still(page)
      const over = (await page.evaluate(`Array.from(document.querySelectorAll('*')).filter((one) => /auto|scroll/.test(getComputedStyle(one).overflowY) && one.clientHeight && one.scrollHeight > one.clientHeight).map((one) => one.tagName + ' ' + (one.getAttribute('aria-label') ?? one.className) + ': ' + (one.scrollHeight - one.clientHeight) + ' px')`)) as string[]
      if (over.length) throw new Error(`It scrolls: ${over.join('; ')}`)
    },
  },
  connect: {
    world: 'plans-none',
    run: async (page) => {
      await plans(page)
      await page.getByRole('button', { name: 'Connect Claude' }).click()
      await page.getByText(/in your browser/).waitFor()
      const open = await page.getByRole('button', { name: 'Open page' }).boundingBox()
      const cancel = await page.getByRole('button', { name: 'Cancel' }).boundingBox()
      if (!open || !cancel || open.y !== cancel.y) throw new Error('Keep both sign-in buttons on one row')
      await page.getByPlaceholder('Paste code').waitFor()
      // No to it, and the row is as it was.
      await page.getByRole('button', { name: 'Cancel' }).click()
      await page.getByRole('button', { name: 'Connect Claude' }).click()
      await page.getByText(/in your browser/).waitFor()
    },
  },
  connected: { world: 'first-day', run: connected },
  'connected-phone': { world: 'first-day', run: async (page) => (await connected(page), await sized(page, 390, 780)) },
  'connected-small': { world: 'first-day', run: async (page) => (await connected(page), await sized(page, 720, 480)) },
  accounts: { world: 'accounts-four', run: async (page) => (await plans(page), await page.getByRole('button', { name: /^Connect ana@/ }).first().click(), await page.getByRole('button', { name: 'Cancel' }).waitFor()) },
  github: { world: 'first-day', run: (page) => at(page, 'github', 'Connect GitHub') },
  'github-phone': { world: 'first-day', run: async (page) => (await at(page, 'github', 'Connect GitHub'), await sized(page, 390, 780)) },
  'github-small': { world: 'first-day', run: async (page) => (await at(page, 'github', 'Connect GitHub'), await sized(page, 720, 480)) },
  'github-waits': {
    world: 'first-day',
    run: async (page) => {
      await at(page, 'github', 'Connect GitHub')
      let release!: () => void
      const ready = new Promise<void>((resolve) => (release = resolve))
      await page.route('**/v1/github/installations/start', async (route) => {
        await ready
        await route.continue()
      })
      await page.getByRole('button', { name: 'Connect GitHub' }).click()
      await page.getByText('Choose repositories in your browser').waitFor()
      const again = page.getByRole('button', { name: 'Open again' })
      const early = await again.isEnabled()
      release()
      if (early) throw new Error('Wait for the GitHub address before offering to open it again')
      await again.click()
      if (await page.getByRole('button', { name: /Waiting for GitHub/ }).count()) throw new Error('Show the waiting state once')
    },
  },
  'github-half': { run: async (page) => (await at(page, 'github', 'Connect GitHub'), await page.getByText('4 repositories').waitFor()) },
  'github-done': {
    world: 'first-day',
    run: async (page) => {
      await at(page, 'github', 'Connect GitHub')
      await page.getByRole('button', { name: 'Connect GitHub' }).click()
      await page.getByText('Choose repositories in your browser').waitFor()
      await pickOnGithub(page)
      // Who the person is there comes by itself.
      await title(page, 'GitHub is connected')
      await still(page)
    },
  },
  work: { world: 'first-day', run: (page) => worked(page, []) },
  'work-two': { world: 'first-day', run: (page) => worked(page, ['Slack', 'Linear']) },
  'work-all': {
    world: 'first-day',
    run: async (page) => {
      await worked(page, ['Slack', 'Linear', 'Google'])
      const org = await page.getByRole('combobox', { name: 'Organization' }).boundingBox()
      const later = await page.getByRole('button', { name: 'Set up later' }).boundingBox()
      if (!org || !later || org.height !== later.height) throw new Error('Align both setup controls')
    },
  },
  'work-phone': { world: 'first-day', run: async (page) => (await worked(page, ['Slack', 'Linear']), await sized(page, 390, 780)) },
  'work-small': { world: 'first-day', run: async (page) => (await worked(page, ['Slack', 'Linear']), await sized(page, 720, 480)) },
  // A server from before one approval brings one product at a time.
  'work-older': {
    world: 'first-day-older',
    refused: '400',
    run: async (page) => {
      await worked(page, [])
      await page.getByRole('button', { name: 'Connect Google' }).click()
      await page.getByText("Calendar and Drive aren't connected yet").waitFor()
      await still(page)
    },
  },
  // The end of the steps is a session with Nexus, which looks for work in what they connected.
  'chat-reads': { world: 'first-chat-slow', run: async (page) => (await ends(page), await page.getByText('one check fails').waitFor(), await page.getByText('Looking for what needs you').waitFor()) },
  'chat-offers': { world: 'first-chat', run: offered },
  'chat-offers-phone': { world: 'first-chat', run: async (page) => (await offered(page), await page.setViewportSize({ width: 390, height: 780 })) },
  'chat-started': {
    world: 'first-chat',
    run: async (page) => {
      await offered(page)
      await page.getByRole('button', { name: 'Not now' }).last().click()
      await page.getByRole('button', { name: /^Start: Get the login fix/ }).click()
      await page.getByText('I will tell you here when it is done').waitFor()
      if (await page.getByRole('button', { name: /^Start: Prepare/ }).count()) throw new Error('An offer that was put off is there')
      await page.getByText('Started', { exact: true }).waitFor()
    },
  },
  // Its first result, and then the question about the mornings.
  'chat-morning': { world: 'first-chat', run: async (page) => (await resulted(page), await page.getByRole('button', { name: 'Yes, at 9:00' }).waitFor()) },
  'chat-morning-on': {
    world: 'first-chat',
    run: async (page) => {
      await resulted(page)
      await page.getByRole('button', { name: 'Yes, at 9:00' }).click()
      await page.getByText('I’ll look every weekday at 9:00').waitFor()
    },
  },
  'chat-morning-phone': { world: 'first-chat', run: async (page) => (await resulted(page), await page.setViewportSize({ width: 390, height: 780 }), await page.getByRole('button', { name: 'Yes, at 9:00' }).waitFor()) },
  'chat-bare': { world: 'signed-up', run: async (page) => (await ends(page), await page.getByRole('button', { name: 'Connect Linear' }).waitFor(), await page.getByRole('button', { name: 'Start with an idea' }).waitFor()) },
  'chat-bare-phone': { world: 'signed-up', run: async (page) => (await ends(page), await page.getByRole('button', { name: 'Start with an idea' }).waitFor(), await page.setViewportSize({ width: 390, height: 780 })) },
  'chat-again': {
    world: 'signed-up',
    run: async (page) => {
      await ends(page)
      await page.getByRole('button', { name: 'Connect Linear' }).click()
      await page.getByRole('button', { name: 'Look for work now' }).click()
      await page.getByText('found nothing that waits for you').waitFor()
    },
  },
  checklist: {
    settings: { setupLeft: ['plan', 'github', 'work'] },
    run: (page) => page.getByRole('region', { name: 'Finish setup' }).waitFor(),
  },
} satisfies Shots
