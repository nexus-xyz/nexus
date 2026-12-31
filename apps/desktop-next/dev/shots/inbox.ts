import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The Inbox: what waits for the person, with the answers, and what their agents finished (dev/fake/worlds/inbox.ts).

const section = (page: Page, name: string) => page.getByRole('region', { name })
const card = (page: Page, name: string) => page.getByRole('main').getByRole('listitem').filter({ hasText: name })

/** A session that this device meets for the first time counts as seen. This makes the night's work news. */
const unseen = async (page: Page) => {
  await page.waitForFunction(() => Object.keys(localStorage).some((key) => key.endsWith('/seen/cs_5_cache')))
  await page.evaluate(() => {
    for (const key of Object.keys(localStorage)) if (key.includes('/seen/')) localStorage.setItem(key, '0')
    sessionStorage.setItem('keeps', '1')
  })
  await page.reload()
}
const morning = (run: (page: Page) => Promise<unknown> = async () => {}, extra: object = {}) => ({
  world: 'inbox',
  path: '/inbox',
  size: [1280, 1180] as [number, number],
  ...extra,
  run: async (page: Page) => {
    await unseen(page)
    await section(page, 'Ready for you').waitFor()
    await page.getByRole('button', { name: 'Ship: Fix the login redirect' }).waitFor()
    await page.getByRole('button', { name: 'Go ahead: Where the team could meet' }).waitFor()
    await page.getByRole('button', { name: 'Give access' }).waitFor()
    await run(page)
  },
})
const needsInput = async (page: Page) => {
  const needs = section(page, 'Needs input')
  await needs.getByRole('heading', { name: /^Needs input/ }).waitFor()
  await needs.getByText('A spending limit stopped 2 calls', { exact: true }).waitFor()
}
const review = (name: string, see: string, extra: object = {}) =>
  morning(async (page) => {
    await page.getByRole('button', { name: `Review “${name}”` }).click()
    await page.getByText(see).first().waitFor()
    const heading = page.getByRole('heading', { name, exact: true })
    assert.ok(await heading.evaluate((el) => el.scrollWidth <= el.clientWidth), 'Review title is cut off')
    const icon = (name: string) => page.getByRole('button', { name, exact: true }).locator('svg').innerHTML()
    assert.notEqual(await icon('Back to the Inbox'), await icon('Previous'), 'Back and Previous look alike')
  }, { size: [1280, 800], ...extra })
const clear = async (page: Page) => {
  const buttons = section(page, 'Ready for you').getByRole('button', { name: /^(Ship|Go ahead|Done): / })
  for (let left = await buttons.count(); left > 0; left--) {
    await buttons.first().click()
    await page.waitForFunction((left) => document.querySelectorAll('section[aria-label="Ready for you"] > ul > li').length < left, left)
  }
}

const answer = (page: Page, status: number, body: unknown = { error: { message: 'The server is having trouble.' } }) => page.route((url) => url.pathname.endsWith('/v1/notifications'), (route) => route.fulfill({ status, json: body }))
const go = (page: Page, to: string) => page.evaluate((hash) => void (location.hash = hash), to)
/** The organization's updates answer `status` from before the view asks. */
const broken = (to: string, status: number, see: (page: Page) => Promise<unknown>, extra: object = {}, body?: unknown) => ({
  refused: 'status of',
  ...extra,
  run: async (page: Page) => {
    await answer(page, status, body)
    await go(page, to)
    await see(page)
  },
})

// A failed read is not a session that finished without a message.
function unread(view: 'card' | 'review', recover = false) {
  return {
    world: 'inbox',
    path: '/inbox',
    run: async (page: Page) => {
      let down = true
      await page.routeWebSocket(/\/engine$/, (socket) => {
        const server = socket.connectToServer()
        socket.onMessage((frame) => {
          const { id, call, args } = JSON.parse(String(frame)) as { id: number; call?: string; args?: { session?: string } }
          if (!down || call !== 'listSessionEvents' || args?.session !== 'cs_1_start') return server.send(frame)
          socket.send(JSON.stringify({ id, error: { type: 'api_error', code: 'internal_error', message: 'Try later.' } }))
        })
      })
      await unseen(page)
      const item = card(page, 'Shorter first run')
      const inList = view === 'card'
      if (inList) await item.evaluate((row) => row.scrollIntoView({ block: 'center' }))
      else await page.getByRole('button', { name: 'Review “Shorter first run”' }).press('Enter')
      const area = inList ? item : page.getByRole('main')
      await area.getByText("Couldn't load the result.").waitFor()
      assert.equal(await area.getByRole('button', { name: /^Done/ }).count(), 0)
      const retry = area.getByRole('button', { name: /Try again/ })
      await retry.waitFor()
      if (!recover) return
      down = false
      await retry.click()
      if (inList) await item.getByRole('button', { name: 'Ship: Shorter first run' }).waitFor()
      else await page.getByText('One screen for the account', { exact: false }).first().waitFor()
    },
  }
}

export default {
  'card-error': unread('card'),
  'review-error': unread('review'),
  'card-retry': unread('card', true),
  'review-retry': unread('review', true),
  you: morning(needsInput),
  'you-fold': morning(undefined, { size: [1280, 800] }),
  'you-narrow': morning(undefined, { size: [820, 1300] }),
  'you-phone': morning(needsInput, { size: [390, 2400] }),
  /** The buttons over a card, and its menu. */
  'you-later': morning(async (page) => {
    await card(page, 'November spend').first().hover()
    await card(page, 'November spend').first().getByRole('button', { name: 'Later' }).click()
    await page.getByRole('menuitem').first().waitFor()
  }, { size: [1280, 800] }),
  /** One press answers, and the card goes. The agent hears it as a message. */
  'you-answered': morning(async (page) => {
    // A press on a card that just came up counts for nothing.
    await page.waitForTimeout(400)
    await card(page, 'Which date library').getByRole('button', { name: 'Temporal' }).click()
    await card(page, 'Which date library').waitFor({ state: 'detached' })
    await card(page, 'npm install').getByRole('button', { name: /^Allow/ }).first().click()
    await card(page, 'npm install').waitFor({ state: 'detached' })
    await page.getByRole('button', { name: 'Give access' }).click()
    await card(page, 'wants to open').waitFor({ state: 'detached' })
    await page.getByRole('button', { name: 'Ship: Fix the login redirect' }).click()
    await card(page, 'Fix the login redirect').waitFor({ state: 'detached' })
    await page.getByText('Shipping “Fix the login redirect”').waitFor()
  }),
  /** Every way an agent asks with choices is answered on its card. */
  choices: { world: 'inbox-questions', path: '/inbox', size: [1280, 900], run: (page) => page.getByRole('group', { name: 'Who may see the invoices?' }).waitFor() },
  'choices-phone': {
    world: 'inbox-questions',
    path: '/inbox',
    size: [390, 844],
    run: async (page) => {
      const tabs = page.getByRole('tablist', { name: 'Questions' })
      await tabs.getByRole('tab', { name: 'Review' }).waitFor()
      assert.ok(await tabs.evaluate((el) => el.scrollWidth <= el.clientWidth), 'Question tabs are cut off')
    },
  },
  'choices-answered': {
    world: 'inbox-questions',
    path: '/inbox',
    size: [1280, 900],
    run: async (page) => {
      await page.getByRole('group', { name: 'How should the old uploads move?' }).waitFor()
      // A press on a card that just came up counts for nothing.
      await page.waitForTimeout(400)
      await page.getByRole('button', { name: /^A few each hour/ }).click()
      await card(page, 'Move the uploads').waitFor({ state: 'detached' })
      const many = page.getByRole('group', { name: 'Which of these settings can go?' })
      await many.getByRole('checkbox', { name: /Compact rows/ }).click()
      await many.getByRole('checkbox', { name: /Old editor/ }).click()
      await many.getByRole('button', { name: 'Submit answer' }).click()
      await many.waitFor({ state: 'detached' })
      await page.getByRole('radio', { name: /Admins/ }).click()
      await page.getByRole('checkbox', { name: /EUR/ }).click()
      await page.getByRole('button', { name: 'Next' }).click()
      await page.getByRole('radio', { name: /Settings/ }).click()
      await page.getByRole('group', { name: 'Send these answers?' }).getByText('EUR').waitFor()
      const tabs = page.getByRole('tablist', { name: 'Questions' })
      assert.ok(await tabs.evaluate((el) => el.scrollWidth <= el.clientWidth), 'Question tabs are cut off')
    },
  },
  'choices-sent': {
    world: 'inbox-questions',
    path: '/inbox',
    run: async (page) => {
      await page.getByRole('radio', { name: /Admins/ }).click()
      await page.getByRole('checkbox', { name: /EUR/ }).click()
      await page.getByRole('button', { name: 'Next' }).click()
      await page.getByRole('radio', { name: /Settings/ }).click()
      await page.getByRole('group', { name: 'Send these answers?' }).getByRole('button', { name: 'Submit answer' }).click()
      await card(page, 'Plan the billing page').waitFor({ state: 'detached' })
      await go(page, '/session/cs_three')
      // The agent has its answers, and goes on.
      await page.getByText('I looked at the code and made a small change.').waitFor()
    },
  },
  /** What Ship says, as the session has it. */
  shipped: morning(async (page) => {
    await page.getByRole('button', { name: 'Ship: Fix the login redirect' }).click()
    await page.getByRole('button', { name: 'Open', exact: true }).click()
    await page.getByText('Looks good. Go ahead and ship it.').waitFor()
  }, { size: [1280, 800] }),
  'review-picture': review('Shorter first run', 'One screen for the account'),
  'review-changes': review('Fix the login redirect', 'All 48 tests pass'),
  'review-page': review('Where the team could meet', 'Should I hold the rooms'),
  'review-words': review('Why the cache misses', 'nobody opened before'),
  'review-narrow': review('Fix the login redirect', 'All 48 tests pass', { size: [390, 800] }),
  /** Asking for a change goes to the session, and the next card is there. */
  'review-ask': morning(async (page) => {
    await page.getByRole('button', { name: 'Review “Shorter first run”' }).click()
    await page.getByRole('textbox', { name: 'Ask for a change' }).fill('Keep the colour step')
    await page.getByRole('button', { name: 'Send', exact: true }).click()
    await page.getByRole('heading', { name: 'November spend' }).waitFor()
    await page.getByText('Sent to “Shorter first run”').waitFor()
  }, { size: [1280, 800] }),
  empty: morning(async (page) => {
    for (const name of ['Pick a date library', 'Update the dependencies', 'Move the docs build']) {
      await card(page, name).first().hover()
      await card(page, name).first().getByRole('button', { name: 'Later' }).click()
      await page.getByRole('menuitem').first().click()
      await section(page, 'Needs input').getByText(name).waitFor({ state: 'detached' })
    }
    await page.getByRole('button', { name: 'Give access' }).click()
    await card(page, 'wants to open').waitFor({ state: 'detached' })
    await card(page, 'wants to use').getByRole('button', { name: 'Decline' }).click()
    await card(page, 'wants to use').waitFor({ state: 'detached' })
    await card(page, 'A spending limit').getByRole('button', { name: 'Done' }).click()
    await clear(page)
    await page.getByRole('heading', { name: 'All caught up' }).waitFor()
  }, { size: [1280, 800] }),
  later: morning(async (page) => {
    await card(page, 'November spend').first().hover()
    await card(page, 'November spend').first().getByRole('button', { name: 'Later' }).click()
    await page.getByRole('menuitem').first().click()
    await page.evaluate(() => (location.hash = '/inbox?view=later'))
    await page.getByRole('button', { name: 'Put back' }).waitFor()
  }, { size: [1280, 800] }),
  done: morning(async (page) => {
    await clear(page)
    await page.evaluate(() => (location.hash = '/inbox?view=done'))
    await card(page, 'Why the cache misses').waitFor()
    // Those that were told to go on work again, so they are not here.
    assert.equal(await page.getByRole('main').getByRole('button', { name: 'Put back' }).count(), 2)
    await card(page, 'November spend').getByRole('button', { name: 'Put back' }).click()
    await card(page, 'November spend').waitFor({ state: 'detached' })
  }, { size: [1280, 800] }),
  updates: morning(async (page) => {
    await page.getByRole('main').getByRole('button', { name: /account changes/ }).click()
    await page.getByRole('main').getByText('Kim Park joined Acme').waitFor()
  }, { size: [1280, 800] }),
  /** A notification is marked at Gateway, and a group opens. */
  'updates-marked': {
    path: '/inbox?view=updates',
    run: async (page) => {
      const shared = card(page, 'Ana shared').first()
      await shared.hover()
      await shared.getByRole('button', { name: 'Done' }).click()
      await shared.waitFor({ state: 'detached' })
      await page.getByRole('button', { name: /2 account changes/ }).click()
      await card(page, 'A new sign-in was approved').last().hover()
      await card(page, 'A new sign-in was approved').last().getByRole('button', { name: 'Mark read' }).click()
      await card(page, 'A new sign-in was approved').last().getByRole('button', { name: 'Mark read' }).waitFor({ state: 'detached' })
    },
  },
  'updates-read': {
    path: '/inbox?view=updates',
    run: async (page) => {
      await page.getByRole('button', { name: 'Read all' }).click()
      await page.locator('button:disabled', { hasText: 'Read all' }).waitFor()
    },
  },
  'updates-off': broken('/inbox?view=updates', 404, (page) => page.getByText('No updates here').waitFor()),
  'updates-error': broken('/inbox?view=updates', 500, (page) => page.getByRole('main').getByRole('button', { name: 'Try again' }).waitFor()),
  'updates-more': {
    refused: 'status of',
    run: async (page) => {
      const note = { id: 'n1', kind: 'requests.member_joined', group: 'requests_and_approvals', subjectText: 'Kim Park joined Acme', createdAt: '2026-12-01T12:00:00Z', updatedAt: '2026-12-01T12:00:00Z', readAt: null, subject: { type: 'organization', id: 'org_acme' }, sources: [], count: 1 }
      await page.route((url) => url.pathname.endsWith('/v1/notifications'), (route) => (new URL(route.request().url()).searchParams.get('cursor') ? route.fulfill({ status: 500, json: { error: { message: 'The server is having trouble.' } } }) : route.fulfill({ json: { items: [note], nextCursor: 'more' } })))
      await go(page, '/inbox?view=updates')
      await page.getByRole('button', { name: 'Load more' }).click()
      await page.getByText(/Couldn't load more/).first().waitFor()
    },
  },
  'updates-refused': {
    refused: 'status of',
    path: '/inbox?view=updates',
    run: async (page) => {
      await page.route((url) => /\/v1\/notifications\/[^/]+\/done$/.test(url.pathname), (route) => route.fulfill({ status: 500, json: { error: { message: 'The server is having trouble.' } } }))
      await card(page, 'Kim Park joined').first().hover()
      await card(page, 'Kim Park joined').first().getByRole('button', { name: 'Done' }).click()
      await page.getByText(/Couldn't save the change/).first().waitFor()
    },
  },
  /** The organization cannot be reached. The sessions of this computer still show, under one line that says so. */
  down: broken('/inbox', 500, async (page) => {
    await page.getByRole('alert').getByRole('button', { name: 'Try again' }).waitFor()
    await section(page, 'Needs input').waitFor()
  }),
  'later-none': { world: 'empty', path: '/inbox?view=later', run: (page) => page.getByText('Nothing for later').waitFor() },
  /** Somebody new, who has nothing yet. */
  new: broken('/inbox', 200, (page) => page.getByRole('heading', { name: 'All caught up' }).waitFor(), { world: 'empty' }, { items: [] }),
} satisfies Shots
