import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const page = (bot: string, tab = 'chat') => `/bot/${bot}?tab=${tab}`
const world = 'bots'
const row = (on: Page, name: string) => on.getByRole('region', { name: 'Bots' }).getByRole('button', { name: new RegExp(`^${name}`) })
const add = async (on: Page, kind: string) => {
  await on.getByRole('button', { name: 'Add', exact: true }).click()
  await on.getByRole('menuitem', { name: kind }).click()
  await on.getByRole('dialog', { name: kind }).waitFor()
}
const member = async (on: Page) => {
  await on.getByRole('article').waitFor()
  assert.ok(await on.getByText(/Opus 5.6 · High/).isVisible())
  assert.ok(await on.getByText('Billed to: Beta Labs budget', { exact: true }).isVisible())
  assert.equal(await on.getByRole('button', { name: /^Model:|^Billed to:/ }).count(), 0)
}

const triggerDelete = async (on: Page) => {
  const more = on.getByRole('article').last().getByRole('button', { name: /^More for/ })
  const ask = async () => {
    await more.press('Enter')
    await on.getByRole('menuitem', { name: 'Delete…' }).press('Enter')
    await on.getByRole('button', { name: 'Cancel', exact: true }).waitFor()
  }
  await ask()
  await on.keyboard.press('Escape')
  await more.and(on.locator(':focus')).waitFor()
  await ask()
  await on.getByRole('button', { name: 'Cancel', exact: true }).click()
  await more.and(on.locator(':focus')).waitFor()
  await ask()
  await on.getByRole('dialog', { name: 'Delete this trigger?' }).waitFor()
}
const triggerDraft = async (on: Page) => {
  const sheet = on.getByRole('dialog', { name: 'Schedule' })
  const instructions = sheet.getByLabel('Trigger instructions')
  const text = 'Look at every open pull request.'
  await add(on, 'Schedule')
  await instructions.fill(text)
  await instructions.press('Escape')
  assert.ok(await sheet.isVisible(), 'Escape discarded the draft')
  await on.mouse.click(4, 100)
  assert.ok(await sheet.isVisible(), 'A press outside discarded the draft')
  assert.equal(await instructions.inputValue(), text)
}
const newBot = async (on: Page) => {
  await on.getByRole('region', { name: 'Bots' }).getByRole('button', { name: 'New bot' }).click()
  await on.getByRole('dialog', { name: 'New bot' }).waitFor()
}
/** A new bot, in its chat. */
const made = async (on: Page) => {
  await newBot(on)
  return named(on)
}
/** Names the bot in the open dialog, creates it, and waits for its greeting. */
const named = async (on: Page) => {
  await on.getByLabel('Name', { exact: true }).fill('Changelog')
  await on.getByRole('button', { name: 'Create bot' }).click()
  // With no plan here, the person says that the budget pays.
  const greeting = on.getByText("Hey, I'm Changelog. What do you want me to do?")
  const budget = on.getByRole('dialog').getByRole('button', { name: /^Use .* budget$/ })
  await greeting.or(budget).waitFor()
  if (await budget.isVisible()) await budget.click()
  await on.getByText("Hey, I'm Changelog. What do you want me to do?").waitFor()
  await on.getByRole('group', { name: 'Examples' }).waitFor()
  return on.getByRole('textbox', { name: 'Message Changelog' })
}
/** Creates it where nobody pays for it yet: the dialog stays, and says what is missing. */
const nobody = async (on: Page) => {
  await on.getByLabel('Name', { exact: true }).fill('Changelog')
  await on.getByRole('button', { name: 'Create bot' }).click()
  await on.getByRole('dialog').getByText('Nobody pays for this bot yet.').waitFor()
}
const unpaid = async (on: Page) => {
  await newBot(on)
  await nobody(on)
}
/** Says what the new bot is for, and waits for its card. */
const tell = async (on: Page, box: Awaited<ReturnType<typeof named>>) => {
  await box.fill('Every weekday at 9, sum up what happened in #engineering')
  await box.press('Enter')
  const card = on.getByRole('region', { name: 'Setup of Changelog' })
  await card.getByRole('button', { name: 'Set it up' }).waitFor()
  assert.equal(await on.getByText('Saved as its instructions').count(), 0, 'the app saved it before the yes')
  return card
}
const proposed = async (on: Page) => tell(on, await made(on))
/** A Claude plan is connected on this computer. */
const withPlan = async (on: Page) => {
  await on.addInitScript(() => Object.assign(globalThis, { samplePlans: { bots: true, approvals: [{ id: 'c_1', agent: 'claude', account: '', email: 'sam@acme.com', plan: 'Claude Max', kept: 'computer' }] } }))
  await on.reload()
  await row(on, 'Shepherd').waitFor()
}

/** The bot's runs wait for `code`. */
const because = async (on: Page, code: string) => {
  await on.route('**/v1/bots/bot_docs/**', async (route) => route.fulfill({ body: (await (await route.fetch()).text()).replaceAll('waiting_for_computer', code), contentType: 'application/json' }))
  await on.reload()
}
const CANT_PAY = "Your plan can't pay for this agent in the cloud. Choose who pays."
/** Gateway takes no bot that a plan pays for. */
const cantPay = (on: Page) =>
  on.route('**/v1/bots{,/bot_shepherd,/bot_deps}', (route) => (route.request().postData()?.includes('"pays":"plan"') ? route.fulfill({ status: 422, json: { error: { code: 'plan_agent_unsupported', message: "Your plan can't pay for this bot. Set pays to credits." } } }) : route.fallback()))

export default {
  sidebar: { world, path: '/', run: (on) => row(on, 'Shepherd, needs input').waitFor() },
  // A bot that waits is under "Needs input" with the sessions, and counts in its number.
  'sidebar-needs': {
    world,
    path: '/',
    run: async (on) => {
      const needs = on.getByRole('button', { name: /^Needs input \d+$/ })
      if ((await needs.getAttribute('aria-expanded')) !== 'true') await needs.click()
      await on.getByRole('button', { name: 'Shepherd, bot, needs input' }).waitFor()
      assert.match((await needs.getAttribute('aria-label')) ?? '', /^Needs input \d+$/)
    },
  },
  'sidebar-all': {
    world,
    path: '/',
    run: async (on) => {
      await row(on, 'All bots').click()
      await row(on, 'Support').waitFor()
      await row(on, 'Fewer bots').waitFor()
    },
  },
  'sidebar-folded': {
    world,
    path: '/',
    run: async (on) => {
      await row(on, 'Shepherd, needs input').waitFor()
      await on.getByRole('button', { name: 'Bots, one needs input' }).or(on.getByRole('button', { name: 'Bots', exact: true })).click()
      await on.getByRole('button', { name: 'Bots, one needs input' }).waitFor()
    },
  },
  // Just after the press: the server said yes.
  'run-now': {
    world,
    path: page('bot_release', 'history'),
    run: async (on) => {
      await on.getByRole('button', { name: 'Run now' }).click()
      await on.getByText('Run requested').waitFor()
      const name = on.getByRole('heading', { name: 'Release notes', exact: true })
      assert.ok(await name.evaluate((el) => el.clientWidth >= el.scrollWidth), 'The bot name fits beside Run now')
    },
  },
  // Another run is under way, so this one waits behind it.
  'run-behind': {
    world,
    path: page('bot_triage', 'history'),
    run: async (on) => {
      // The narrow history table hides the message column.
      await on.getByText('Which of the new issues').first().waitFor({ state: 'attached' })
      await on.getByRole('button', { name: 'Run now' }).click()
      await on.getByText('Run queued').waitFor()
    },
  },
  // No budget left: the server takes the press, and the run says why it did not start.
  'run-no-budget': {
    world: 'bots-broke',
    path: page('bot_release', 'history'),
    run: async (on) => {
      await on.getByRole('button', { name: 'Run now' }).click()
      await on.getByText('Run requested').waitFor()
      await on.getByRole('button', { name: /monthly limit/i }).click()
    },
  },
  'run-refused': {
    world: 'bots-full',
    refused: '429',
    path: page('bot_triage', 'history'),
    run: async (on) => {
      await on.getByRole('button', { name: 'Run now' }).click()
      await on.getByText(/didn't run/).waitFor()
    },
  },
  'run-narrow': { world, path: page('bot_triage', 'history'), size: [390, 780], run: (on) => on.getByRole('button', { name: 'Run now' }).waitFor() },
  'run-member': { world: 'bots-member', path: page('bot_release', 'history'), run: (on) => on.getByRole('heading', { name: 'Release notes' }).waitFor() },
  edit: {
    world,
    path: page('bot_triage', 'overview'),
    run: async (on) => {
      await on.getByRole('button', { name: 'Edit', exact: true }).click()
      await on.getByRole('dialog', { name: 'Edit Triage' }).getByLabel('Instructions').fill('Sort new issues twice a day, and label each one.')
    },
  },
  'edit-phone': {
    world,
    path: page('bot_triage', 'overview'),
    size: [390, 844],
    run: async (on) => {
      await on.getByRole('button', { name: 'Edit', exact: true }).click()
      await on.getByRole('dialog', { name: 'Edit Triage' }).getByRole('combobox', { name: 'Visibility' }).scrollIntoViewIfNeeded()
    },
  },
  // A step up in what it may send asks first.
  'edit-trust': {
    world,
    path: page('bot_triage', 'overview'),
    run: async (on) => {
      await on.getByRole('button', { name: 'Edit', exact: true }).click()
      await on.getByRole('dialog').getByRole('combobox', { name: 'Trust' }).click()
      await on.getByRole('option', { name: 'Trusted' }).click()
      await on.getByRole('button', { name: 'Save' }).click()
      await on.getByRole('button', { name: 'Allow and save' }).waitFor()
    },
  },
  // Somebody else changed the instructions while the form was open.
  'edit-clash': {
    world,
    path: page('bot_triage', 'overview'),
    run: async (on) => {
      await on.getByRole('button', { name: 'Edit', exact: true }).click()
      await on.getByRole('dialog').getByLabel('Instructions').fill('Sort new issues twice a day.')
      await on.route('**/v1/bots/bot_triage', async (route) => route.fulfill({ json: { ...((await (await route.fetch()).json()) as object), job: 'Sort new issues on Mondays only.' } }))
      await on.getByRole('button', { name: 'Save' }).click()
      await on.getByText('Someone else changed this bot').waitFor()
    },
  },
  // Nexus's own page, with its runs as the website's page of it has them.
  nexus: {
    world,
    // This world has bots and no service of Nexus's own, which the page asks for its morning brief.
    refused: '503',
    path: '/nexus',
    run: async (on) => {
      await on.getByRole('region', { name: 'Runs' }).getByRole('button', { name: 'Run now' }).click()
      await on.getByText('Run requested').waitFor()
    },
  },
  'sidebar-none': { world: 'bots-none', path: '/', run: (on) => on.getByRole('region', { name: 'Bots' }).getByText('New bot', { exact: true }).waitFor() },
  // The plan pays, and its run starts while the app is open. The same bot on a computer where no plan is connected waits.
  plan: {
    world: 'bots-plan',
    path: page('bot_shepherd'),
    run: async (on) => {
      await withPlan(on)
      await on.getByRole('button', { name: /^Billed to/ }).click()
      await on.getByRole('radio', { name: /^Claude plan/ }).click()
      await on.getByRole('radio', { name: /^Claude plan/, checked: true }).waitFor()
    },
  },
  'plan-chatgpt': {
    world: 'bots-chatgpt',
    path: page('bot_deps'),
    run: async (on) => {
      await on.getByRole('button', { name: /^Billed to/ }).click()
      const saved = on.waitForResponse((response) => response.url().endsWith('/v1/bots/bot_deps') && response.request().method() === 'PATCH')
      await on.getByRole('radio', { name: /^ChatGPT plan/ }).click()
      assert.deepEqual((await saved).request().postDataJSON(), { pays: 'plan' })
      await on.getByRole('radio', { name: /^ChatGPT plan/, checked: true }).waitFor()
      const approval = on.waitForResponse((response) => response.url().endsWith('/v1/bots/bot_deps') && response.request().method() === 'PATCH')
      await on.getByRole('button', { name: 'Authorize the current ChatGPT login' }).click()
      assert.deepEqual((await approval).request().postDataJSON(), { pays: 'plan' })
      await on.getByText('ChatGPT login authorized for this bot').waitFor()
    },
  },
  // Nobody picked who pays: the plan does, as it does for a session, and the dialog has no billing choice.
  'plan-first': {
    world: 'bots-plan',
    path: page('bot_shepherd'),
    run: async (on) => {
      await withPlan(on)
      await newBot(on)
      assert.equal(await on.getByRole('dialog').getByRole('button', { name: /^Billed to/ }).count(), 0, 'the dialog asks who pays')
      await named(on)
      await on.getByRole('button', { name: 'Billed to: Claude plan' }).waitFor()
    },
  },
  'plan-runs': {
    world: 'bots-plan',
    path: page('bot_docs'),
    run: async (on) => {
      await withPlan(on)
      const box = on.getByRole('textbox', { name: /^Message / })
      await box.fill('Check the quick start again')
      await box.press('Enter')
      await on.getByText('All five checks pass on').waitFor()
    },
  },
  'plan-waits': {
    world: 'bots-plan',
    path: page('bot_docs'),
    run: async (on) => {
      await on.getByText('Waiting for your computer').waitFor()
      await on.getByRole('button', { name: /^Billed to/ }).click()
      await on.getByText('Connect your Claude plan in Settings first.').waitFor()
      const plan = on.getByRole('radio', { name: /^Claude plan/, checked: true })
      assert.ok(await plan.isDisabled())
      assert.equal(await plan.locator('svg').count(), 1, 'the disabled selection needs a check mark')
      assert.equal(await on.getByRole('radio', { checked: false }).locator('svg').count(), 0)
    },
  },
  // Gateway says that no plan can run this bot's agent on a machine.
  'plan-cant-run': {
    world: 'bots-plan',
    path: page('bot_docs'),
    run: async (on) => {
      await because(on, 'plan_unsupported')
      await on.getByText('No plan can run this agent in the cloud').waitFor()
      await on.getByRole('button', { name: 'Change billing' }).waitFor()
    },
  },
  'plan-not-heard': {
    world: 'bots-plan',
    path: page('bot_docs'),
    run: async (on) => {
      await because(on, 'no_plan')
      await on.getByText('Waiting for your Claude plan').waitFor()
    },
  },
  // Gateway refuses the plan for this agent, and the person says who pays instead.
  'plan-refused-new': {
    world: 'bots-plan',
    refused: '422',
    path: page('bot_shepherd'),
    run: async (on) => {
      await withPlan(on)
      await cantPay(on)
      await newBot(on)
      await on.getByLabel('Name', { exact: true }).fill('Changelog')
      await on.getByRole('button', { name: 'Create bot' }).click()
      await on.getByRole('dialog').getByText(CANT_PAY).waitFor()
      await on.getByRole('dialog').getByRole('button', { name: /^Use .* budget$/ }).waitFor()
    },
  },
  'plan-chatgpt-refused': {
    world: 'bots-chatgpt',
    refused: '422',
    path: page('bot_deps'),
    run: async (on) => {
      await cantPay(on)
      await on.getByRole('button', { name: /^Billed to/ }).click()
      await on.getByRole('radio', { name: /^ChatGPT plan/ }).click()
      await on.getByText(CANT_PAY).waitFor()
      await on.getByRole('radio', { name: /budget/, checked: true }).waitFor()
    },
  },
  'plan-refused-change': {
    world: 'bots-plan',
    refused: '422',
    path: page('bot_shepherd'),
    run: async (on) => {
      await withPlan(on)
      await cantPay(on)
      await on.getByRole('button', { name: /^Billed to/ }).click()
      await on.getByRole('radio', { name: /^Claude plan/ }).click()
      await on.getByText(CANT_PAY).waitFor()
      await on.keyboard.press('Escape')
      await on.getByRole('button', { name: /^Use .* budget$/ }).waitFor()
    },
  },
  menu: {
    world,
    path: '/',
    run: async (on) => {
      await row(on, 'Triage').click({ button: 'right' })
      await on.getByRole('menuitem', { name: 'Delete…' }).waitFor()
    },
  },
  rename: {
    world,
    path: '/',
    run: async (on) => {
      await row(on, 'Triage').click({ button: 'right' })
      await on.getByRole('menuitem', { name: 'Rename' }).click()
      await on.getByLabel('Bot name').fill('Morning triage')
      await on.getByLabel('Bot name').press('Enter')
      await row(on, 'Morning triage').waitFor()
    },
  },
  delete: {
    world,
    refused: '403',
    path: page('bot_triage'),
    run: async (on) => {
      await row(on, 'Triage').click({ button: 'right' })
      await on.getByRole('menuitem', { name: 'Delete…' }).click()
      await on.getByText("This can't be undone.").waitFor()
    },
  },
  chat: {
    world,
    refused: '403',
    path: page('bot_triage'),
    run: async (on) => {
      const newest = on.getByText('I am reading their threads.')
      await newest.waitFor()
      // The chat stays at its end while the steps of the older runs come in above.
      await on.waitForTimeout(500)
      const box = await newest.boundingBox()
      if (!box || box.y > 700) throw new Error('The chat is not at its end')
    },
  },
  // The next start holds the place of the bots, so no project moves under the pointer.
  held: {
    world,
    run: async (on) => {
      const project = on.getByRole('navigation', { name: 'Sessions' }).getByRole('button', { name: 'api', exact: true })
      const top = async () => (await project.boundingBox())!.y
      await on.getByRole('button', { name: /^Shepherd/ }).waitFor()
      const before = await top()
      // Each load of a picture begins with an empty storage, and this one is a second start.
      await on.addInitScript((kept) => void Object.assign(localStorage, JSON.parse(kept)), await on.evaluate(() => JSON.stringify(localStorage)))
      await on.reload()
      await project.waitFor()
      const first = await top()
      await on.getByRole('button', { name: /^Shepherd/ }).waitFor()
      const after = await top()
      if (first !== before || after !== before) throw new Error(`The projects moved: ${before}, ${first}, ${after}`)
    },
  },
  settings: {
    world,
    path: '/settings?section=bots',
    run: async (on) => {
      await on.getByRole('button', { name: 'Triage', exact: true }).last().waitFor()
    },
  },
  'company-spend': {
    world,
    path: '/settings?section=bots',
    run: async (on) => {
      const table = on.getByRole('table', { name: 'Company bots: spend' })
      await table.getByText('Never').waitFor()
      await table.scrollIntoViewIfNeeded()
    },
  },
  'company-spend-phone': {
    world,
    size: [390, 844],
    path: '/settings?section=bots',
    run: async (on) => {
      const table = on.getByRole('table', { name: 'Company bots: spend' })
      await table.getByText('Never').waitFor()
      await table.scrollIntoViewIfNeeded()
    },
  },
  'chat-send': {
    world,
    path: page('bot_shepherd'),
    run: async (on) => {
      await on.getByText('Merge it anyway?').first().waitFor()
      const box = on.getByRole('textbox', { name: /Message/ })
      await box.fill('Yes, and tell me when it is out')
      await box.press('Enter')
      await on.getByText('Yes, and tell me when it is out').waitFor()
    },
  },
  'chat-steps': {
    world,
    path: page('bot_shepherd'),
    run: async (on) => {
      await on.getByText('so I stopped before the merge.').waitFor()
    },
  },
  model: {
    world,
    path: page('bot_shepherd'),
    run: async (on) => {
      await on.getByRole('button', { name: /^Model: Opus/ }).click()
      await on.getByRole('combobox', { name: 'Search models' }).waitFor()
      await on.getByRole('option', { name: /Codex/ }).first().waitFor()
    },
  },
  // A bot that did nothing yet looks as a new session does. The first message takes the box to the foot, cursor and all.
  first: { world, path: page('bot_deps'), run: (on) => on.getByRole('heading', { name: 'Dependencies', level: 2 }).waitFor() },
  'first-narrow': { world, path: page('bot_deps'), size: [720, 480], run: (on) => on.getByRole('textbox', { name: /^Message / }).waitFor() },
  'first-sent': {
    world,
    path: page('bot_deps'),
    run: async (on) => {
      const box = on.getByRole('textbox', { name: /^Message / })
      await on.getByRole('heading', { name: 'Dependencies', level: 2 }).waitFor()
      const was = (await box.boundingBox())!.y
      await box.fill('Look at the open updates')
      await box.press('Enter')
      await on.getByRole('article').first().waitFor()
      assert.ok((await box.boundingBox())!.y > was + 100, 'the box stays in the middle')
      assert.ok(await box.evaluate((field) => field === document.activeElement), 'the cursor is gone')
    },
  },
  talk: { world: 'bots-talk', path: page('bot_shepherd'), run: (on) => on.getByText('Let me look at your open reviews.').waitFor() },
  // Saved with the key that a session has, listed under the box, and brought back.
  drafts: {
    world: 'bots-talk',
    path: page('bot_shepherd'),
    run: async (on) => {
      const box = on.getByRole('textbox', { name: /^Message / })
      for (const words of ['Look at the open reviews again', 'Tell Kim about the release']) {
        await box.fill(words)
        await box.press('Control+s')
        await on.waitForFunction(() => document.querySelector<HTMLTextAreaElement>('[data-composer]')?.value === '')
      }
      await box.press('Control+s')
      await on.getByRole('button', { name: 'Tell Kim about the release', exact: true }).press('Enter')
      await on.getByRole('button', { name: 'Saved drafts (1)' }).waitFor()
      await on.waitForFunction(() => document.querySelector<HTMLTextAreaElement>('[data-composer]')?.value === 'Tell Kim about the release')
      await on.getByRole('button', { name: 'Saved drafts (1)' }).click()
      await on.getByRole('button', { name: 'Look at the open reviews again', exact: true }).waitFor()
    },
  },
  'talk-open': {
    world: 'bots-talk',
    path: page('bot_shepherd'),
    run: async (on) => {
      await on.getByText('Let me look at your open reviews.').waitFor()
      await on.getByRole('button', { name: /3 quiet checks/ }).click()
      await on.getByRole('button', { name: /CI failed on #412/ }).click()
      await on.getByText('drop-legacy-id').scrollIntoViewIfNeeded()
    },
  },
  'talk-skip': {
    world: 'bots-talk',
    path: page('bot_shepherd'),
    run: async (on) => {
      const row = on.getByText('2 events · #415 has new commits')
      await row.waitFor()
      await on.getByRole('button', { name: 'Skip' }).click()
      await row.waitFor({ state: 'detached' })
      await on.getByText('Skipped').first().waitFor()
    },
  },
  'talk-stop': {
    world: 'bots-talk',
    path: page('bot_shepherd'),
    run: async (on) => {
      await on.getByRole('button', { name: /^Stop/ }).click()
      await on.getByRole('button', { name: /^Stop/ }).waitFor({ state: 'detached' })
    },
  },
  'talk-fresh': {
    world: 'bots-talk',
    path: page('bot_docs'),
    run: async (on) => {
      await on.getByText('#412 is green now.').first().waitFor()
      await on.getByRole('button', { name: /^More for|^More$/ }).last().click()
      await on.getByRole('menuitem', { name: 'Start fresh…' }).click()
      await on.getByText('The bot forgets this conversation').waitFor()
    },
  },
  'talk-history': { world: 'bots-talk', path: page('bot_shepherd', 'history'), run: (on) => on.getByRole('button', { name: /CI failed on #412/ }).click() },
  'talk-narrow': { world: 'bots-talk', path: page('bot_shepherd'), size: [720, 700], run: (on) => on.getByText('Let me look at your open reviews.').waitFor() },
  'chat-failed': {
    world,
    path: page('bot_docs'),
    run: async (on) => {
      await on.getByRole('article').waitFor()
      const name = on.getByRole('heading', { name: 'Docs checker', exact: true })
      assert.ok(await name.evaluate((el) => el.clientWidth >= el.scrollWidth), 'The bot name fits above the conversation')
    },
  },
  'chat-paused': { world, path: page('bot_digest'), run: (on) => on.getByRole('button', { name: 'Resume' }).waitFor() },
  overview: { world, path: page('bot_triage', 'overview'), run: (on) => on.getByRole('article').nth(3).waitFor() },
  'trigger-delete': { world, path: page('bot_triage', 'overview'), run: triggerDelete },
  'trigger-delete-phone': { world, path: page('bot_triage', 'overview'), size: [390, 844], run: triggerDelete },
  'trigger-deleted': {
    world,
    path: page('bot_triage', 'overview'),
    run: async (on) => {
      await triggerDelete(on)
      const dialog = on.getByRole('dialog', { name: 'Delete this trigger?' })
      await dialog.getByRole('button', { name: 'Delete', exact: true }).click()
      await dialog.waitFor({ state: 'detached' })
      await on.getByRole('article', { name: 'A webhook call' }).waitFor({ state: 'detached' })
      assert.equal(await on.getByRole('article').count(), 3)
    },
  },
  schedule: {
    world,
    path: page('bot_triage', 'overview'),
    run: async (on) => {
      await add(on, 'Schedule')
      await on.getByRole('radio', { name: 'Cron' }).or(on.getByRole('tab', { name: 'Cron' })).first().click()
      await on.getByLabel('Cron expression').fill('0 25 * * 1-5')
    },
  },
  'trigger-draft': { world, path: page('bot_triage', 'overview'), run: triggerDraft },
  'trigger-draft-phone': { world, path: page('bot_triage', 'overview'), size: [390, 844], run: triggerDraft },
  'trigger-dismiss': {
    world,
    path: page('bot_triage', 'overview'),
    run: async (on) => {
      const sheet = on.getByRole('dialog', { name: 'Schedule' })
      const instructions = sheet.getByLabel('Trigger instructions')
      for (const name of ['Cancel', 'Close']) {
        await add(on, 'Schedule')
        await instructions.fill('Discard this draft.')
        await sheet.getByRole('button', { name, exact: true }).click()
        await sheet.waitFor({ state: 'hidden' })
      }
      await add(on, 'Schedule')
      await instructions.fill('Undo this.')
      await instructions.clear()
      await instructions.press('Escape')
      await sheet.waitFor({ state: 'hidden' })
    },
  },
  'trigger-saved': {
    world,
    path: page('bot_shepherd', 'overview'),
    run: async (on) => {
      await on.getByText('No triggers yet.').waitFor()
      await add(on, 'Schedule')
      await on.getByLabel('Trigger instructions').fill('Look at every open pull request.')
      await on.getByRole('button', { name: 'Add trigger' }).click()
      await on.getByRole('article').waitFor()
    },
  },
  slack: {
    world,
    path: page('bot_triage', 'overview'),
    run: async (on) => {
      await add(on, 'Slack channel')
      await on.getByRole('combobox', { name: 'Channel' }).waitFor()
    },
  },
  github: { world, path: page('bot_triage', 'overview'), run: (on) => add(on, 'GitHub event') },
  history: {
    world,
    path: page('bot_triage', 'history'),
    run: async (on) => {
      await on.getByRole('button', { name: /flaky test/ }).click()
      await on.getByText('Sessions', { exact: true }).waitFor()
    },
  },
  'history-older': {
    world,
    path: page('bot_triage', 'history'),
    run: async (on) => {
      await on.getByRole('button', { name: 'Older' }).click()
      await on.getByRole('button', { name: 'Older' }).click()
      await on.getByText(/^41–/).waitFor()
    },
  },
  gone: { world, refused: '404', path: page('bot_nope'), run: (on) => on.getByText("This bot isn't available").waitFor() },
  company: { world, path: page('bot_release', 'overview'), run: (on) => on.getByRole('article').waitFor() },
  member: { world: 'bots-member', path: page('bot_release', 'overview'), run: member },
  'member-phone': { world: 'bots-member', path: page('bot_release', 'overview'), size: [390, 844], run: member },
  narrow: { world, path: page('bot_triage', 'history'), size: [860, 700], run: (on) => on.getByRole('button', { name: /flaky test/ }).waitFor() },
  'new-bot': { world, path: '/', run: newBot },
  // Beside the model: the cloud until the person picks this computer.
  'new-bot-local': {
    world: 'bots-local',
    path: '/',
    run: async (on) => {
      await newBot(on)
      const place = on.getByRole('radiogroup', { name: 'Runs on' })
      assert.equal(await place.getByRole('radio', { name: 'Cloud' }).getAttribute('aria-checked'), 'true')
      await place.getByRole('radio', { name: 'This computer' }).click()
      await on.getByLabel('Name', { exact: true }).fill('Local scout')
      await place.getByRole('radio', { name: 'This computer', checked: true }).waitFor()
    },
  },
  'new-bot-local-made': {
    world: 'bots-local',
    path: '/',
    run: async (on) => {
      await newBot(on)
      await on.getByRole('radiogroup', { name: 'Runs on' }).getByRole('radio', { name: 'This computer' }).click()
      await on.getByLabel('Name', { exact: true }).fill('Local scout')
      const made = on.waitForRequest((request) => request.method() === 'POST' && request.url().endsWith('/v1/bots'))
      await on.getByRole('button', { name: 'Create bot' }).click()
      assert.equal((await made).postDataJSON().runsOn, 'local')
      await on.getByText("Hey, I'm Local scout. What do you want me to do?").waitFor()
    },
  },
  'local-overview': {
    world: 'bots-local',
    path: page('bot_triage', 'overview'),
    run: async (on) => {
      await on.getByText('Runs on its owner’s computer while Nexus is open there.', { exact: false }).waitFor()
      assert.equal(await on.getByRole('radio', { name: 'This computer' }).getAttribute('aria-checked'), 'true')
    },
  },
  'new-bot-wrong': {
    world,
    path: '/',
    run: async (on) => {
      await newBot(on)
      await on.getByLabel('Name', { exact: true }).fill('triage')
      await on.getByRole('button', { name: 'Create bot' }).click()
      await on.getByText('You have a bot with this name. Pick another.').waitFor()
    },
  },
  // No plan can pay here, so it is not created before the person says who pays.
  'new-bot-unpaid': { world, path: '/', run: unpaid },
  'new-bot-unpaid-phone': {
    world,
    path: '/settings?section=bots',
    size: [390, 844],
    run: async (on) => {
      await on.getByRole('button', { name: 'New bot', exact: true }).last().click()
      await nobody(on)
    },
  },
  'new-bot-phone': {
    world,
    path: '/settings?section=bots',
    size: [390, 844],
    run: async (on) => {
      await on.getByRole('button', { name: 'New bot', exact: true }).last().click()
      await on.getByRole('dialog', { name: 'New bot' }).waitFor()
    },
  },
  'new-bot-made-phone': {
    world,
    path: '/settings?section=bots',
    size: [390, 844],
    run: async (on) => {
      await on.getByRole('button', { name: 'New bot', exact: true }).last().click()
      await named(on)
    },
  },
  'new-bot-company': {
    world,
    path: '/settings?section=bots',
    run: async (on) => {
      await on.getByRole('button', { name: 'New company bot' }).click()
      await on.getByRole('dialog', { name: /^New bot for/ }).waitFor()
    },
  },
  // It speaks first, with examples for what is connected.
  'new-bot-made': { world, path: '/', run: async (on) => void (await made(on)) },
  // The answer is what it does from now on.
  'new-bot-told': {
    world,
    path: '/',
    run: async (on) => {
      const box = await made(on)
      await box.fill('Write the changelog each Friday, from the pull requests that were merged.')
      await box.press('Enter')
      // It ran, and it says that Fridays need a trigger, whatever its answer was.
      await on.getByRole('article', { name: 'Message and run' }).getByText('All five checks pass').waitFor()
      await on.getByRole('note').getByRole('button', { name: 'Add trigger' }).waitFor()
      assert.equal(await on.getByText("Hey, I'm Changelog.").count(), 1, 'the greeting left the chat')
    },
  },
  // Told in words, it shows what it understood. Nothing changes before the yes.
  setup: { world: 'bots-setup', path: '/', run: async (on) => void (await proposed(on)) },
  'setup-phone': {
    world: 'bots-setup',
    path: '/settings?section=bots',
    size: [390, 844],
    run: async (on) => {
      await on.getByRole('button', { name: 'New bot', exact: true }).last().click()
      await tell(on, await named(on))
    },
  },
  'setup-accepted': {
    world: 'bots-setup',
    path: '/',
    run: async (on) => {
      const card = await proposed(on)
      // A press right after the card came up may have been meant for something else.
      await on.waitForTimeout(700)
      await card.getByRole('button', { name: 'Set it up' }).click()
      await card.getByText('Done', { exact: true }).waitFor()
      await on.getByRole('tab', { name: 'Overview' }).click()
      await on.getByText('Weekdays at 09:00').or(on.getByText(/09:00/)).first().waitFor()
      await on.getByRole('tab', { name: 'Chat' }).click()
      await card.getByText('Done', { exact: true }).waitFor()
    },
  },
  // When its triggers would fire: the next runs of a schedule, the recent events of a GitHub trigger, and none for Slack.
  'setup-preview': {
    world: 'bots-self-setup',
    path: page('bot_docs'),
    run: async (on) => {
      const card = on.getByRole('region', { name: 'Setup of Docs checker' }).filter({ has: on.getByRole('button', { name: 'Set it up' }) })
      await card.getByText(/^Next: /).waitFor()
      await card.getByText('Push to main: Fix the quick start').waitFor()
      await card.scrollIntoViewIfNeeded()
    },
  },
  // It set itself up without asking, and it can be undone for a while. A no and an undo say so.
  'setup-applied': {
    world: 'bots-self-setup',
    path: page('bot_docs'),
    run: async (on) => {
      const card = on.getByRole('region', { name: 'Setup of Docs checker' }).filter({ hasText: 'Check every link' })
      await card.getByRole('button', { name: 'Undo' }).waitFor()
      await card.scrollIntoViewIfNeeded()
    },
  },
  'setup-undo': {
    world: 'bots-self-setup',
    path: page('bot_docs'),
    run: async (on) => {
      const card = on.getByRole('region', { name: 'Setup of Docs checker' }).filter({ hasText: 'Check every link' })
      await card.getByRole('button', { name: 'Undo' }).click()
      await card.getByText('Undone', { exact: true }).waitFor()
      await on.getByRole('tab', { name: 'Overview' }).click()
      await on.getByText('No triggers yet.').waitFor()
    },
  },
  'setup-declined': {
    world: 'bots-self-setup',
    path: page('bot_docs'),
    run: async (on) => {
      await on.getByText('Declined', { exact: true }).waitFor()
      await on.getByText('Undone', { exact: true }).scrollIntoViewIfNeeded()
    },
  },
  'setup-no': {
    world: 'bots-self-setup',
    path: page('bot_docs'),
    run: async (on) => {
      const card = on.getByRole('region', { name: 'Setup of Docs checker' }).filter({ has: on.getByRole('button', { name: 'Set it up' }) })
      await card.getByRole('button', { name: 'Decline', exact: true }).click()
      await on.getByText('Declined', { exact: true }).nth(1).waitFor()
    },
  },
  // Nexus proposes a bot in its chat. The yes makes it, and opens it.
  'new-bot-proposed': { world: 'bots-self-setup', refused: '503', path: '/nexus', run: (on) => on.getByRole('region', { name: 'New bot: Friday notes' }).getByRole('button', { name: 'Yes, create it' }).waitFor() },
  'new-bot-yes': {
    world: 'bots-self-setup',
    refused: '503',
    path: '/nexus',
    run: async (on) => {
      const card = on.getByRole('region', { name: 'New bot: Friday notes' })
      await card.getByRole('button', { name: 'Yes, create it' }).waitFor()
      // A press right after the card came up may have been meant for something else.
      await on.waitForTimeout(700)
      await card.getByRole('button', { name: 'Yes, create it' }).click()
      await on.getByRole('heading', { name: 'Friday notes' }).waitFor()
    },
  },
  // Its owner changed it on its page since.
  'setup-outdated': { world: 'bots-setup', path: page('bot_docs'), run: (on) => on.getByText('The setup of Docs checker changed since. Ask it again.').waitFor() },
  'new-bot-told-phone': {
    world,
    path: '/settings?section=bots',
    size: [390, 844],
    run: async (on) => {
      await on.getByRole('button', { name: 'New bot', exact: true }).last().click()
      const box = await named(on)
      await box.fill('Write the changelog each Friday.')
      await box.press('Enter')
      await on.getByRole('note').getByRole('button', { name: 'Add trigger' }).waitFor()
    },
  },
} satisfies Shots
