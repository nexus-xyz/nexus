import { strict as assert } from 'node:assert'
import type { Locator, Page } from 'playwright-core'
import { touch } from './phone-composer'
import type { Shots } from './shots'
import { open } from './picker'

// A session in the cloud on the person's own plan: connected in place, and then it starts by itself.

const send = async (page: Page) => {
  await page.locator('main').getByRole('button', { name: /Opus/ }).last().waitFor()
  await page.getByRole('textbox').fill('Make the quick start shorter')
  await page.getByRole('textbox').press('Enter')
}
/** Until `then` is there. A fast Enter, before the page knows the billing, is asked about first: the person starts it then. */
const sendUntil = async (page: Page, then: Locator) => {
  await send(page)
  const start = page.getByRole('button', { name: 'Start', exact: true })
  await start.or(then).first().waitFor()
  if (await start.isVisible()) await start.click()
  await then.waitFor()
}
const until = async (check: () => void) => {
  for (const end = Date.now() + 8_000; ; await new Promise((resolve) => setTimeout(resolve, 60)))
    try {
      return check()
    } catch (error) {
      if (Date.now() > end) throw error
    }
}
const card = (page: Page) => page.getByRole('region', { name: 'Connect Claude' })
/** The browser's tab was closed: the person ends the wait, and can sign in again at once. */
const cancelsAndSignsInAgain = async (page: Page) => {
  const again = page.getByRole('button', { name: 'Sign in again' })
  const cancel = page.getByRole('button', { name: 'Cancel', exact: true })
  await again.click()
  await cancel.click()
  await cancel.waitFor({ state: 'detached' })
  assert.equal(await page.getByText("Couldn't sign in").count(), 0)
  await again.click()
  await cancel.waitFor()
}
const account = (page: Page, name: RegExp) => page.getByRole('tab', { name })
/** What the host says from the start. */
const given = async (page: Page, view: object) => {
  await page.addInitScript((view) => void Object.assign(globalThis, { samplePlans: view }), view)
  await page.reload()
}
const offer = (page: Page) => page.getByRole('region', { name: 'Claude in the cloud' })
/** Somebody without an account signs in to Nexus. */
const joins = async (page: Page) => {
  await page.evaluate("location.hash = '#/'")
  // The page that opens takes the focus once it is there.
  await page.getByRole('button', { name: 'Review' }).waitFor()
  await page.getByRole('button', { name: 'Sign in', exact: true }).first().click()
  await page.getByRole('region', { name: /without an account/ }).getByRole('button', { name: /^Sign (up|in)/ }).first().click()
  await page.getByRole('button', { name: /^Sam Example/ }).waitFor()
}
const pickCloud = async (page: Page) => {
  const main = page.locator('[data-view]:not([inert])')
  await main.getByRole('button', { name: /^(app|api|website|docs)$/ }).first().click()
  await page.getByRole('option', { name: /docs/ }).or(page.getByRole('menuitemcheckbox', { name: /docs/ })).first().click()
  await main.getByRole('button', { name: 'Cloud', exact: true }).waitFor()
}
const signsOut = async (page: Page) => {
  await page.getByRole('button', { name: /^Sam Example/ }).click()
  await page.getByRole('menuitem', { name: 'Sign out' }).click()
}
const removed = (keyboard: boolean) => ({
  world: 'cloud-devices',
  path: '/settings?section=agents',
  run: async (page: Page) => {
    const remove = page.getByRole('button', { name: 'Remove Studio Mac' })
    const stop = page.getByRole('checkbox', { name: 'Stop these sessions too' })
    const confirm = page.getByRole('dialog').getByRole('button', { name: 'Remove' })
    if (keyboard) {
      await remove.press('Enter')
      await stop.press('Space')
    } else {
      await remove.click()
      await stop.click()
    }
    const sent = page.waitForRequest((request) => request.url().includes('/devices/tok_1/remove'))
    if (keyboard) await confirm.press('Enter')
    else await confirm.click()
    assert.equal((await sent).postData(), '{"stopSessions":true}')
    await page.getByText("Couldn't stop 1 session", { exact: true }).waitFor()
    await page.getByText('Studio Mac').waitFor({ state: 'detached' })
    await page.getByText(/Check “Move the docs build to the new runner”/).waitFor()
    const open = page.getByRole('button', { name: 'Open session', exact: true })
    await open.waitFor()
    if (keyboard) {
      await open.press('Enter')
      await page.waitForURL(/#\/session\/cs_deploy/)
      await page.getByText('The runner has no Node 22 image.').waitFor()
    }
  },
})
/** Words in the box of a session on a plan, and then all of those stop. */
const stopsAll = async (page: Page) => {
  await page.locator('main textarea:not([inert] *)').fill('Also shorten the title')
  await page.waitForTimeout(700)
  await page.evaluate("location.hash = '#/settings?section=agents'")
  await page.getByRole('button', { name: 'Remove Studio Mac' }).click()
  await page.getByRole('checkbox', { name: 'Stop these sessions too' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Remove' }).click()
  await page.getByText("Couldn't stop 1 session", { exact: true }).waitFor()
  await page.evaluate("location.hash = '#/session/cs_docs'")
  await page.getByText('You stopped the cloud sessions on your plans.').waitFor()
}
/** An Enter while the page still reads who pays. Answers the starts from then on. */
async function tooEarly(page: Page) {
  const starts: string[] = []
  page.on('request', (request) => request.method() === 'POST' && request.url().includes('/v1/sessions') && starts.push(request.postData() ?? ''))
  await page.route('**/v1/agents/access', (route) => void setTimeout(() => void route.continue(), 6_000))
  await page.reload()
  await send(page)
  await page.getByRole('status').filter({ hasText: 'This session will use your Claude plan (ana@acme.com).' }).getByRole('button', { name: 'Start' }).waitFor()
  assert.equal(await page.getByRole('button', { name: 'Check again' }).count(), 0)
  assert.deepEqual(starts, [])
  return starts
}

/** The card of a cloud start that waits for its person's sign-in. */
const signIn = (page: Page, plan = 'ChatGPT') => page.getByRole('group', { name: `Sign in to ${plan} to start this session` })
/** Nothing of an approval, and no second box that asks for the same. */
const asksOnce = async (page: Page) => {
  assert.equal(await page.getByRole('button', { name: /^(Allow|Approve|Deny)/ }).count(), 0)
  assert.equal(await page.getByRole('button', { name: 'Sign in', exact: true }).count(), 1)
  assert.equal(await page.getByRole('region', { name: /on this machine$/ }).count(), 0)
}
const startWaits = (more: object = {}, run: (page: Page) => Promise<unknown> = async () => {}): Shots[string] => ({
  world: 'sign-in-start',
  path: '/session/cs_start_chatgpt',
  ...more,
  run: async (page) => {
    await signIn(page).getByRole('button', { name: 'Sign in' }).waitFor()
    await asksOnce(page)
    await run(page)
  },
})
/** Someone else's session: only its owner can sign in, so there is nothing to press. */
const startWatched = (more: object = {}, plan = 'ChatGPT'): Shots[string] => ({
  world: 'sign-in-start-watched',
  refused: '404',
  path: '/session/cs_start_chatgpt',
  ...more,
  run: async (page) => {
    await page.getByRole('group', { name: `This session starts once its owner signs in to ${plan}` }).waitFor()
    assert.equal(await page.getByRole('button', { name: 'Sign in', exact: true }).count(), 0)
    await page.getByText('Waiting for its owner', { exact: true }).first().waitFor()
  },
})
const showsCode = async (page: Page) => {
  await signIn(page).getByRole('button', { name: 'Sign in' }).click()
  await signIn(page).getByRole('button', { name: 'Open page' }).waitFor()
  await signIn(page).getByLabel('Code', { exact: true }).waitFor()
}
const PHONE = { size: [390, 844] as [number, number] }
/** Each button of the card has room for a finger, and nothing is past the edge. */
const underFinger = async (page: Page, step: (page: Page) => Promise<unknown> = async () => {}) => {
  await touch(page)
  await step(page)
  for (const button of await signIn(page).getByRole('button').all()) {
    const box = (await button.boundingBox())!
    assert.ok(box.x >= 0 && box.x + box.width <= 390, `${await button.innerText()}: ${JSON.stringify(box)}`)
    // It is drawn smaller than the 44 px that a finger presses.
    const pressed = await button.evaluate((own) => {
      const { left, top, width, height } = own.getBoundingClientRect()
      return [-21, 21].every((off) => own.contains(document.elementFromPoint(left + width / 2, top + height / 2 + off)))
    })
    assert.ok(pressed, `${await button.innerText()}: a finger misses it`)
  }
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), 'the page scrolls sideways')
}

const openModels = async (page: Page) => {
  await page.locator('main').getByRole('button', { name: /^Model:/ }).waitFor()
  await page.keyboard.press('ControlOrMeta+/')
  await page.getByRole('combobox', { name: 'Search models' }).waitFor()
}

export default {
  // The organization has no provider key: a plan is the only way, and nothing else is offered.
  noKey: {
    world: 'cloud-no-key',
    path: '/?project=pr_docs',
    run: async (page) => {
      await send(page)
      await card(page).getByRole('button', { name: 'Connect Claude' }).waitFor()
      assert.equal(await card(page).getByRole('button', { name: /this time$/ }).count(), 0)
    },
  },
  noKeyModels: {
    world: 'cloud-no-key',
    path: '/?project=pr_docs',
    run: async (page) => {
      await openModels(page)
      await page.getByRole('tab', { name: /^Nexus/ }).click()
      await page.getByText('There is no provider key yet.').waitFor()
    },
  },
  connect: {
    world: 'cloud-plan',
    path: '/?project=pr_docs',
    run: async (page) => {
      await send(page)
      await card(page).getByRole('button', { name: 'Connect Claude' }).waitFor()
      assert.equal(await page.getByRole('textbox').inputValue(), 'Make the quick start shorter')
    },
  },
  approving: {
    world: 'cloud-plan',
    path: '/?project=pr_docs',
    run: async (page) => {
      // It stays in the middle of it.
      await given(page, { offers: { claude: 'on', codex: 'on' }, approving: [{ id: 'cloud:1', agent: 'claude', account: '', state: 'waiting', link: 'https://claude.com/cai/oauth/authorize?client_id=fake' }] })
      await send(page)
      await card(page).getByRole('button', { name: 'Open page' }).waitFor()
    },
  },
  // One press on Connect, and the start goes on by itself.
  starts: {
    world: 'cloud-plan',
    path: '/?project=pr_docs',
    run: async (page) => {
      const starts: string[] = []
      page.on('request', (request) => request.method() !== 'GET' && request.url().includes('/v1/sessions') && starts.push(`${request.method()} ${request.postData()}`))
      await send(page)
      await card(page).getByRole('button', { name: 'Connect Claude' }).click()
      await page.waitForURL(/#\/session\/(?!new_)/)
      assert.match(starts[0]!, /"payer":"plan","planAccount":"device"/)
    },
  },
  // They send it and go somewhere else at once: its machine still gets the plan.
  leaves: {
    world: 'slow-start-plan',
    path: '/?project=pr_docs',
    run: async (page) => {
      const given: string[] = []
      page.on('request', (request) => request.method() === 'POST' && request.url().endsWith('/plan-login/machine') && given.push(request.url()))
      await sendUntil(page, page.getByText('Waiting for a machine').or(page.getByText('Getting a machine')).first())
      await page.evaluate(() => void (location.hash = '#/settings?section=agents'))
      await page.getByText('Keep Nexus open here').waitFor()
      await until(() => assert.ok(given.length > 0))
    },
  },
  // ChatGPT ended it: the person connects it again.
  refused: {
    world: 'cloud-refused',
    path: '/settings?section=agents',
    run: async (page) => {
      await page.getByRole('listitem', { name: 'ChatGPT', exact: true }).getByRole('button', { name: 'Connect again ChatGPT' }).waitFor()
      const local = page.getByRole('listitem', { name: 'Claude', exact: true })
      await local.getByRole('button', { name: 'Connect Claude' }).waitFor()
      assert.match(await local.innerText(), /Not connected for the cloud/)
    },
  },
  // A cloud start waits for its person: one card, one button, and the sign-in that is there already.
  startWaits: startWaits(),
  startWaitsPhone: startWaits(PHONE, (page) => underFinger(page)),
  startWaitsCode: startWaits({}, showsCode),
  startWaitsCodePhone: startWaits(PHONE, (page) => underFinger(page, showsCode)),
  // Somebody typed the code: the card goes, and the agent works.
  startGoesOn: startWaits({ world: 'sign-in-start-quick' }, async (page) => {
    await signIn(page).getByRole('button', { name: 'Sign in' }).click()
    await signIn(page).waitFor({ state: 'detached' })
    await page.getByRole('log').getByText('Finished', { exact: false }).or(page.getByRole('log').locator('p').nth(1)).first().waitFor()
  }),
  startStops: startWaits({}, async (page) => {
    await page.getByRole('button', { name: /^Stop/ }).last().click()
    await signIn(page).waitFor({ state: 'detached' })
  }),
  // The machine sleeps by now. The turn still waits, so Stop is there, and the card goes at once.
  startAsleep: startWaits({ world: 'sign-in-start-asleep' }, async (page) => {
    await page.getByRole('button', { name: /^Stop/ }).last().waitFor()
    assert.equal(await page.getByRole('button', { name: 'Wake', exact: true }).count(), 0)
  }),
  startAsleepStops: startWaits({ world: 'sign-in-start-asleep' }, async (page) => {
    await page.getByRole('button', { name: /^Stop/ }).last().click()
    await signIn(page).waitFor({ state: 'detached' })
  }),
  startWatched: startWatched(),
  startWatchedPhone: startWatched(PHONE),
  startWatchedClaude: startWatched({ path: '/session/cs_start_claude' }, 'Claude'),
  startWaitsClaude: {
    world: 'sign-in-start',
    path: '/session/cs_start_claude',
    run: async (page) => {
      await signIn(page, 'Claude').getByRole('button', { name: 'Sign in' }).waitFor()
      await asksOnce(page)
    },
  },
  // Connected here: this app gives the login to the machine, and the start goes on by itself.
  startGoesOnClaude: {
    world: 'sign-in-start',
    path: '/session/cs_start_claude',
    run: async (page) => {
      const given = page.waitForRequest((request) => request.method() === 'POST' && request.url().endsWith('/cs_start_claude/plan-login/machine'))
      await signIn(page, 'Claude').getByRole('button', { name: 'Sign in' }).click()
      await given
      await signIn(page, 'Claude').waitFor({ state: 'detached' })
    },
  },
  startWaitsInbox: {
    world: 'sign-in-start',
    path: '/inbox',
    run: async (page) => {
      await signIn(page).getByRole('button', { name: 'Sign in' }).waitFor()
      await signIn(page, 'Claude').getByRole('button', { name: 'Sign in' }).waitFor()
      assert.equal(await page.getByRole('button', { name: /^(Allow|Approve|Deny)/ }).count(), 0)
    },
  },
  startWaitsInboxPhone: { world: 'sign-in-start', path: '/inbox', ...PHONE, run: async (page) => void (await signIn(page).getByRole('button', { name: 'Sign in' }).waitFor()) },
  startWaitsInboxCode: { world: 'sign-in-start', path: '/inbox', run: showsCode },
  // Claude's sign-in is in another app of the person's: the session waits, and nothing else pays.
  waits: {
    world: 'cloud-waits',
    path: '/session/cs_docs',
    run: async (page) => void (await page.getByRole('region', { name: 'Claude on this machine' }).getByRole('button', { name: 'Connect Claude' }).waitFor()),
  },
  // This app has it: nobody has to do a thing.
  waitsNot: {
    world: 'cloud-devices',
    path: '/session/cs_docs',
    run: async (page) => {
      // Before the reload or after it: the machine gets it once, and then does not want one any more.
      const has = page.waitForResponse(async (response) => response.url().endsWith('/plan-login/machine') && (response.request().method() === 'POST' ? response.ok() : ((await response.json()) as { wanted: boolean }).wanted === false))
      await page.reload()
      await has
      assert.equal(await page.getByRole('region', { name: 'Claude on this machine' }).count(), 0)
    },
  },
  connected: { world: 'cloud-plans', path: '/settings?section=agents', run: async (page) => void (await page.getByText('Keep Nexus open here').waitFor()) },
  // Another sign-in than its person's: it reads, stops and deletes, and nothing else is offered.
  personOnly: {
    world: 'cloud-person-only',
    path: '/session/cs_docs',
    run: async (page) => {
      await page.getByText('It is now four steps.').waitFor()
      // The app learns it from the first refusal.
      await page.locator('[data-bottom-bar]').getByRole('textbox').fill('Go on')
      await page.keyboard.press('Enter')
      await page.getByText('only its owner can continue it').last().waitFor()
      await page.getByRole('button', { name: 'Sign in again' }).waitFor()
      assert.equal(await page.locator('[data-bottom-bar]').getByRole('textbox').count(), 0)
      assert.equal(await page.getByRole('button', { name: 'Show the terminal' }).count(), 0)
    },
  },
  personOnlySigningIn: {
    world: 'cloud-person-only',
    path: '/session/cs_docs',
    run: async (page) => {
      await page.getByText('It is now four steps.').waitFor()
      await page.locator('[data-bottom-bar]').getByRole('textbox').fill('Go on')
      await page.keyboard.press('Enter')
      await cancelsAndSignsInAgain(page)
    },
  },
  // The organization has machines of its own: the plan is not offered there, and the person reads why.
  ownCloud: {
    world: 'cloud-own',
    path: '/settings?section=agents',
    run: async (page) => {
      await page.getByText("your Claude and ChatGPT plans can't be used there").waitFor()
      const plans = page.getByRole('list', { name: 'Your plans' })
      await plans.getByText('ana@personal.dev', { exact: true }).waitFor()
      assert.doesNotMatch(await plans.innerText(), /Cloud only/)
      assert.equal(await plans.getByText('Connected', { exact: true }).count(), 1)
    },
  },
  ownCloudStart: {
    world: 'cloud-own',
    path: '/?project=pr_docs',
    run: async (page) => {
      await send(page)
      await page.getByText("your Claude and ChatGPT plans can't be used there").waitFor()
      assert.equal(await page.getByRole('button', { name: /^Connect/ }).count(), 0)
    },
  },
  ownCloudPicker: {
    world: 'cloud-own',
    path: '/?project=pr_docs',
    run: async (page) => {
      await open(page)
      await page.getByText("your Claude and ChatGPT plans can't be used there").waitFor()
      assert.equal(await page.getByRole('tablist', { name: 'Accounts' }).getByRole('tab').count(), 1)
    },
  },
  // One yes for this device, on Nexus's own page.
  allow: { world: 'cloud-allow', path: '/settings?section=agents', run: async (page) => void (await page.getByText('Allow this device in Nexus').waitFor()) },
  allowSession: { world: 'cloud-allow', path: '/session/cs_docs', run: async (page) => void (await page.getByText('to continue this session. It runs on your plan.').waitFor()) },
  allowStart: {
    world: 'cloud-allow',
    path: '/?project=pr_docs',
    run: async (page) => {
      await send(page)
      await card(page).getByText('Allow this device in Nexus').waitFor()
    },
  },
  // They come back with the yes, and the start goes on by itself, once.
  allowed: {
    world: 'cloud-allow',
    path: '/?project=pr_docs',
    run: async (page) => {
      const starts: string[] = []
      page.on('request', (request) => request.method() === 'POST' && request.url().includes('/v1/sessions') && starts.push(request.postData() ?? ''))
      const list = page.waitForRequest((request) => /\/v1\/plan-logins(\?|$)/.test(request.url()))
      await page.reload()
      const asked = await list
      await send(page)
      const opens = page.waitForEvent('popup')
      // Nothing answers at that address here, so what counts is what the browser asks for.
      const asks = page.context().waitForEvent('request', (request) => /\/device\/plan-logins\?org=org_acme&device=tok_here$/.test(request.url()))
      await card(page).getByRole('button', { name: 'Open Nexus' }).click()
      await asks
      await (await opens).close()
      assert.deepEqual(starts, [])
      await page.evaluate(([url, headers]) => fetch(url, { method: 'POST', headers: { ...headers, 'idempotency-key': 'yes-1' } }), [asked.url().replace('/plan-logins', '/plan-logins/sample-yes'), await asked.allHeaders()] as const)
      await page.evaluate(() => void window.dispatchEvent(new Event('focus')))
      await page.waitForURL(/#\/session\/(?!new_)/)
      assert.equal(starts.length, 1)
      assert.match(starts[0]!, /"payer":"plan","planAccount":"device"/)
    },
  },
  devices: { world: 'cloud-devices', path: '/settings?section=agents', run: async (page) => void (await page.getByText('Studio Mac').scrollIntoViewIfNeeded()) },
  devicesRemove: {
    world: 'cloud-devices',
    path: '/settings?section=agents',
    run: async (page) => {
      await page.getByRole('button', { name: 'Remove Studio Mac' }).click()
      await page.getByRole('dialog').getByText('Shorten the quick start').waitFor()
    },
  },
  devicesRemoved: removed(false),
  devicesKeyboard: removed(true),
  // Only a device with a yes takes one away: where to say it, and then the same button again.
  devicesAsk: {
    world: 'cloud-devices-ask',
    path: '/settings?section=agents',
    refused: '403',
    run: async (page) => {
      await page.getByRole('button', { name: 'Remove Studio Mac' }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Remove' }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Open Nexus' }).waitFor()
    },
  },
  signOut: { world: 'cloud-devices', run: async (page) => void (await signsOut(page), await page.getByRole('dialog').getByText('Shorten the quick start').waitFor()) },
  // One does not stop: they hear of it while they can still do something, and nothing signed out.
  signOutLeft: {
    world: 'cloud-devices',
    path: '/?project=pr_docs',
    run: async (page) => {
      await signsOut(page)
      await page.getByRole('checkbox', { name: 'Stop these sessions too' }).click()
      const sent = page.waitForRequest((request) => request.url().endsWith('/v1/plan-logins/stop-sessions'))
      await page.getByRole('dialog').getByRole('button', { name: 'Sign out' }).click()
      assert.equal((await sent).postData(), '{}')
      await page.getByText("Couldn't stop 1 session.").waitFor()
    },
  },
  signedOut: {
    world: 'cloud-devices',
    path: '/?project=pr_docs',
    run: async (page) => {
      await signsOut(page)
      const out = page.getByRole('dialog').getByRole('button', { name: 'Sign out' })
      await page.getByRole('checkbox', { name: 'Stop these sessions too' }).click()
      await out.click()
      await page.getByRole('checkbox', { name: 'Stop this session too' }).click()
      await out.click()
      await page.getByRole('heading', { name: /Nexus/ }).waitFor()
    },
  },
  signOutAsk: {
    world: 'cloud-devices-ask',
    path: '/?project=pr_docs',
    refused: '403',
    run: async (page) => {
      await signsOut(page)
      await page.getByRole('checkbox', { name: 'Stop these sessions too' }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Sign out' }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Open Nexus' }).waitFor()
    },
  },
  // Nothing runs on a plan: the question that was always there, and from the menu none.
  signOutNone: {
    world: 'cloud-plans',
    path: '/settings?section=account',
    run: async (page) => {
      await page.locator('main').getByRole('button', { name: 'Sign out' }).click()
      await page.getByRole('dialog').getByText('Any other Nexus app').waitFor()
      assert.equal(await page.getByRole('checkbox').count(), 0)
    },
  },
  signOutAtOnce: { world: 'cloud-plans', path: '/?project=pr_docs', run: async (page) => void (await signsOut(page), await page.getByRole('heading', { name: /Nexus/ }).waitFor()) },
  // They stopped all of them: this one offers a new session, with the words that were typed here.
  stopped: { world: 'cloud-devices', path: '/session/cs_docs', run: stopsAll },
  stoppedNew: {
    world: 'cloud-devices',
    path: '/session/cs_docs',
    run: async (page) => {
      await stopsAll(page)
      await page.getByRole('button', { name: 'New session' }).last().click()
      await page.waitForFunction(() => document.querySelector<HTMLTextAreaElement>('[data-view]:not([inert]) textarea')?.value === 'Also shorten the title')
    },
  },
  // The server had this start before, and says which session it made.
  startBefore: {
    world: 'cloud-start-before',
    path: '/?project=pr_docs',
    refused: '409',
    run: async (page) => {
      const starts: string[] = []
      page.on('request', (request) => request.method() === 'POST' && request.url().endsWith('/v1/sessions') && starts.push(request.postData() ?? ''))
      await sendUntil(page, page.getByText('This session had already started', { exact: true }))
      assert.match(page.url(), /#\/session\/cs_docs/)
      assert.equal(starts.length, 1)
    },
  },
  startLate: {
    world: 'cloud-start-late',
    path: '/?project=pr_docs',
    refused: '409',
    run: async (page) => {
      await sendUntil(page, page.getByRole('alert').getByText('while this one was starting'))
      await page.getByRole('log').getByText('Make the quick start shorter', { exact: true }).waitFor()
    },
  },
  // An open session on a login: another account of the same plan can take over, and nothing else changes.
  sessionLogin: {
    world: 'cloud-session-login',
    path: '/session/cs_docs',
    run: async (page) => {
      const changes: string[] = []
      page.on('request', (request) => request.method() === 'PUT' && request.url().endsWith('/plan-login') && changes.push(request.postData() ?? ''))
      await open(page)
      assert.equal(await account(page, /ana@acme\.com · ChatGPT/).getAttribute('aria-current'), 'true')
      await account(page, /personal\.dev/).click()
      await page.getByRole('listbox', { name: 'Models' }).getByRole('option').first().click()
      await page.locator('[role=tab][aria-current=true]').and(account(page, /personal\.dev/)).waitFor()
      assert.deepEqual(changes, ['{"loginId":"pln_2"}'])
      await account(page, /ana@acme\.com · ChatGPT/).click()
      await page.getByText('the next time its agent starts').waitFor()
    },
  },
  // One that cannot change shows its own, and no other.
  sessionLoginStays: {
    world: 'cloud-session-login',
    path: '/session/cs_deploy',
    run: async (page) => {
      await open(page)
      await account(page, /ana@acme\.com · ChatGPT/).waitFor()
      assert.equal(await account(page, /personal\.dev/).count(), 0)
      assert.equal(await account(page, /^Connect/).count(), 0)
    },
  },
  // One that started without a login: nothing is said of one, and none can be added.
  sessionLoginNone: {
    world: 'cloud-plans',
    path: '/session/cs_docs',
    run: async (page) => {
      await open(page)
      await page.waitForTimeout(500)
      assert.equal(await account(page, /ana@|Connect/).count(), 0)
    },
  },
  // The server lets no plan run in the cloud: nothing to connect, and what is there can be disconnected.
  off: {
    world: 'cloud-off',
    path: '/settings?section=agents',
    run: async (page) => {
      await page.getByText("Cloud sessions run on your organization's key.").waitFor()
      const claude = page.getByRole('listitem', { name: 'Claude', exact: true })
      await claude.getByText('Not available in the cloud right now').first().waitFor()
      assert.equal(await page.getByRole('main').getByRole('button', { name: /^Connect/ }).count(), 0)
      await claude.getByRole('button', { name: 'More for ana@personal.dev' }).click()
      await page.getByRole('menuitem', { name: 'Disconnect' }).waitFor()
    },
  },
  // A plan was to pay and cannot: the person says yes to credits, or nothing starts.
  offStart: {
    world: 'cloud-off',
    path: '/?project=pr_docs',
    run: async (page) => {
      const starts: string[] = []
      page.on('request', (request) => request.method() === 'POST' && request.url().includes('/v1/sessions') && starts.push(request.url()))
      await send(page)
      const box = page.getByRole('region', { name: 'Claude in the cloud' })
      await box.getByText("can't be used in the cloud right now").waitFor()
      await box.getByRole('button', { name: "Use your organization's key this time" }).waitFor()
      assert.equal(await box.getByRole('button', { name: /^Connect/ }).count(), 0)
      assert.deepEqual(starts, [])
    },
  },
  // A sign-in from before Nexus recorded the app.
  signInAgain: {
    world: 'cloud-plan',
    path: '/settings?section=agents',
    run: async (page) => {
      await given(page, { offers: { claude: undefined, codex: undefined }, signInAgain: true })
      await page.getByText('Sign in to Nexus again').waitFor()
      await page.getByRole('button', { name: 'Connect ChatGPT', exact: true }).waitFor()
      assert.equal(await page.getByRole('button', { name: 'Connect Claude', exact: true }).count(), 0)
      assert.equal(await page.getByText(/in the cloud too/).count(), 0)
    },
  },
  signingInAgain: {
    world: 'cloud-plan',
    path: '/settings?section=agents',
    run: async (page) => {
      await given(page, { offers: { claude: undefined, codex: undefined }, signInAgain: true })
      await cancelsAndSignsInAgain(page)
    },
  },
  // An Enter before the page knows who pays: nothing starts before the person read it. The next one does.
  early: { world: 'cloud-plans', path: '/?project=pr_docs', run: async (page) => void (await tooEarly(page)) },
  earlyAgain: {
    world: 'cloud-plans',
    path: '/?project=pr_docs',
    run: async (page) => {
      const starts = await tooEarly(page)
      // Back on New session, which waits for the word on who pays.
      await page.getByRole('button', { name: 'Edit message' }).click()
      await page.getByRole('main').getByText('What should we build?').waitFor()
      await page.waitForTimeout(7_000)
      await page.getByRole('textbox').first().press('Enter')
      await page.waitForURL(/#\/session\/(?!new_)/)
      assert.match(starts[0]!, /"planAccount":"device"/)
    },
  },
  // Its button is that next send.
  earlyStart: {
    world: 'cloud-plans',
    path: '/?project=pr_docs',
    run: async (page) => {
      const starts = await tooEarly(page)
      await page.getByRole('button', { name: 'Start', exact: true }).click()
      await page.waitForURL(/#\/session\/(?!new_)/)
      assert.equal(starts.length, 1)
      assert.match(starts[0]!, /"planAccount":"device"/)
    },
  },
  // Files cannot go with it: said as soon as they are there, and a send does nothing.
  files: {
    world: 'cloud-plans',
    path: '/?project=pr_docs',
    run: async (page) => {
      const starts: string[] = []
      page.on('request', (request) => request.method() === 'POST' && request.url().includes('/v1/sessions') && starts.push(request.url()))
      await page.locator('main').getByRole('button', { name: /Opus/ }).last().waitFor()
      await page.getByRole('textbox').fill('Make the quick start shorter')
      await page.locator('main input[type=file]').setInputFiles({ name: 'log.txt', mimeType: 'text/plain', buffer: Buffer.from('x') })
      await page.getByText("A cloud session on your own plan can't take files yet.").waitFor()
      await page.getByRole('textbox').press('Enter')
      await page.waitForTimeout(500)
      assert.deepEqual(starts, [])
    },
  },
  // A cloud that takes them: they go up first, and the start names them.
  filesGo: {
    world: 'cloud-plan-files',
    path: '/?project=pr_docs',
    run: async (page) => {
      const starts: string[] = []
      page.on('request', (request) => request.method() === 'POST' && request.url().includes('/v1/sessions') && starts.push(request.postData() ?? ''))
      await page.locator('main').getByRole('button', { name: /Opus/ }).last().waitFor()
      await page.getByRole('textbox').fill('Make the quick start shorter')
      await page.locator('main input[type=file]').setInputFiles({ name: 'log.txt', mimeType: 'text/plain', buffer: Buffer.from('x') })
      await page.waitForTimeout(500)
      assert.equal(await page.getByText("A cloud session on your own plan can't take files yet.").count(), 0)
      const start = page.getByRole('button', { name: 'Start', exact: true })
      await page.getByRole('textbox').press('Enter')
      await start.or(page.locator('#root')).first().waitFor()
      if (await start.isVisible()) await start.click()
      await page.waitForURL(/#\/session\/(?!new_)/)
      assert.equal(starts.length, 1)
      assert.match(starts[0]!, /"attachments":\["[^"]+"\]/)
    },
  },
  // At the limit in the cloud: the account can change, and nothing goes on before its agent starts again.
  sessionLimit: {
    world: 'cloud-session-limit',
    path: '/session/cs_docs',
    run: async (page) => void (await page.getByRole('button', { name: 'Switch to ana@personal.dev' }).waitFor()),
  },
  sessionLimitSwitched: {
    world: 'cloud-session-limit',
    path: '/session/cs_docs',
    run: async (page) => {
      const changes: string[] = []
      page.on('request', (request) => request.method() === 'PUT' && request.url().endsWith('/plan-login') && changes.push(request.postData() ?? ''))
      await page.getByRole('button', { name: 'Switch to ana@personal.dev' }).click()
      await page.getByText(/^Switched to ana@personal\.dev\./).waitFor()
      assert.deepEqual(changes, ['{"loginId":"pln_2"}'])
    },
  },
  // Another choice while it waits: that start is over, for it is no longer what the screen shows.
  changedMind: {
    world: 'cloud-plan',
    path: '/?project=pr_docs',
    run: async (page) => {
      const starts: string[] = []
      page.on('request', (request) => request.method() === 'POST' && request.url().includes('/v1/sessions') && starts.push(request.url()))
      await send(page)
      await card(page).waitFor()
      await open(page)
      await account(page, /Nexus/).click()
      await page.getByRole('listbox', { name: 'Models' }).getByRole('option').first().click()
      await card(page).waitFor({ state: 'detached' })
      assert.equal(await page.getByRole('textbox').first().inputValue(), 'Make the quick start shorter')
      assert.deepEqual(starts, [])
    },
  },
  // The person changes their mind: nothing started, and their words are still there.
  later: {
    world: 'cloud-plan',
    path: '/?project=pr_docs',
    run: async (page) => {
      await send(page)
      await card(page).getByRole('button', { name: 'Not now' }).click()
      await card(page).waitFor({ state: 'detached' })
      assert.equal(await page.getByRole('textbox').inputValue(), 'Make the quick start shorter')
    },
  },
  // The picker in the cloud: each connected account, and the one that pays.
  accounts: {
    world: 'cloud-plans',
    path: '/?project=pr_docs',
    run: async (page) => {
      await open(page)
      assert.equal(await account(page, /ana@acme\.com · Claude plan/).getAttribute('aria-current'), 'true')
      await account(page, /personal\.dev/).click()
      await page.getByRole('listbox', { name: 'Models' }).getByRole('option').first().click()
      await page.keyboard.press('Escape')
      await open(page)
      assert.equal(await account(page, /personal\.dev/).getAttribute('aria-current'), 'true')
    },
  },
  offer: {
    world: 'cloud-plan',
    path: '/?project=pr_docs',
    run: async (page) => {
      await open(page)
      await account(page, /Connect your ChatGPT plan/).waitFor()
      await account(page, /Connect your Claude plan/).waitFor()
    },
  },
  // The server keeps no login: this computer gives the machine its plan, and nobody has to do a thing.
  direct: {
    world: 'cloud-direct',
    path: '/?project=pr_docs',
    run: async (page) => {
      const starts: string[] = []
      page.on('request', (request) => request.method() === 'POST' && request.url().endsWith('/v1/sessions') && starts.push(request.postData() ?? ''))
      await send(page)
      await card(page).getByRole('button', { name: 'Connect Claude' }).click()
      await page.waitForURL(/#\/session\/(?!new_)/)
      assert.match(starts[0]!, /"payer":"plan"/)
      assert.doesNotMatch(starts[0]!, /planAccount/)
      await page.waitForTimeout(1_000)
      assert.equal(await page.getByRole('region', { name: /on this machine/ }).count(), 0)
    },
  },
  // ChatGPT there: the session waits for a code.
  machineCode: {
    world: 'cloud-direct',
    path: '/session/cs_docs',
    run: async (page) => {
      await given(page, { offers: { claude: 'off', codex: 'off' }, machines: { cs_docs: { state: 'code', agent: 'codex', machine: 'cm_cs_docs' } } })
      await page.getByRole('region', { name: 'ChatGPT on this machine' }).getByLabel('Code', { exact: true }).waitFor()
      await page.getByText('Only approve this code if you started this sign-in yourself.').waitFor()
    },
  },
  // Once somebody typed it, nothing is left to say.
  machineDone: {
    world: 'cloud-direct-quick',
    path: '/session/cs_docs',
    run: async (page) => {
      await given(page, { offers: { claude: 'off', codex: 'off' }, machines: { cs_docs: { state: 'code', agent: 'codex', machine: 'cm_cs_docs' } } })
      const box = page.getByRole('region', { name: 'ChatGPT on this machine' })
      await box.waitFor()
      await box.waitFor({ state: 'detached' })
    },
  },
  machineFailed: {
    world: 'cloud-direct',
    path: '/session/cs_docs',
    run: async (page) => {
      await given(page, { offers: { claude: 'off' }, machines: { cs_docs: { state: 'failed', agent: 'claude' } } })
      await page.getByRole('region', { name: 'Claude on this machine' }).getByRole('button', { name: 'Try again' }).waitFor()
    },
  },
  // The plan first, and then an account: the cloud is offered where they look, with one button and no dialog.
  joins: {
    world: 'joins-with-plan',
    search: '&none',
    path: '/settings?section=agents',
    run: async (page) => {
      await page.evaluate('window.open = () => null')
      const row = page.getByRole('listitem', { name: 'Claude', exact: true })
      await row.getByText('Connected', { exact: true }).waitFor({ state: 'attached' })
      assert.equal(await page.getByText('in the cloud too').count(), 0)
      await joins(page)
      await page.evaluate("location.hash = '#/settings?section=agents'")
      await row.getByText('Use your Claude plan in the cloud too').waitFor()
      assert.equal(await row.getByRole('button', { name: 'Connect Claude' }).count(), 1)
      assert.equal(await page.getByRole('dialog').count(), 0)
    },
  },
  joinsCloud: {
    world: 'joins-with-plan',
    search: '&none',
    path: '/settings?section=agents',
    run: async (page) => {
      await page.evaluate('window.open = () => null')
      await page.getByRole('listitem', { name: 'Claude', exact: true }).getByText('Connected', { exact: true }).waitFor({ state: 'attached' })
      await joins(page)
      await pickCloud(page)
      await offer(page).getByRole('button', { name: 'Connect Claude' }).waitFor()
    },
  },
  // Once: a no is a no, also for the next cloud session.
  joinsNo: {
    world: 'joins-with-plan',
    search: '&none',
    path: '/settings?section=agents',
    run: async (page) => {
      await page.evaluate('window.open = () => null')
      await page.getByRole('listitem', { name: 'Claude', exact: true }).getByText('Connected', { exact: true }).waitFor({ state: 'attached' })
      await joins(page)
      await pickCloud(page)
      await offer(page).getByRole('button', { name: 'Not now' }).click()
      await offer(page).waitFor({ state: 'detached' })
      await page.evaluate("location.hash = '#/settings?section=agents'")
      await page.getByRole('button', { name: 'Connect Claude' }).waitFor()
      await page.evaluate("location.hash = '#/'")
      await pickCloud(page)
      await page.waitForTimeout(500)
      assert.equal(await offer(page).count(), 0)
    },
  },
} satisfies Shots
