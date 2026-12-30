import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const actions = async (page: Page) => {
  const screen = await page.context().newCDPSession(page)
  await screen.send('Emulation.setTouchEmulationEnabled', { enabled: true })
  const message = page.getByRole('article').filter({ hasText: 'The new docs are live' })
  const reply = message.getByRole('button', { name: 'Reply in thread' })
  const text = message.getByText(/The new docs are live/)
  await text.scrollIntoViewIfNeeded()
  assert.equal(await reply.evaluate((el) => getComputedStyle(el).pointerEvents), 'none', 'A hidden action can take a tap')
  const box = await text.boundingBox()
  assert.ok(box)
  await screen.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: box.x + box.width / 2, y: box.y + box.height / 2 }] })
  await screen.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] })
  await message.and(page.locator(':focus')).waitFor()
  assert.ok(await reply.evaluate((el) => el.checkVisibility({ checkOpacity: true }) && getComputedStyle(el).pointerEvents === 'auto'), 'Tapping the message did not reveal its actions')
}

export default {
  actions: { world: 'channels', path: '/channel/general', run: actions },
  'actions-phone': { world: 'channels', path: '/channel/general', size: [390, 844], run: actions },
  // The consent, before any press.
  slack: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('tab', { name: 'Channels', exact: true }).click()
      await page.getByRole('button', { name: 'Connect Slack', exact: true }).click()
      await page.getByRole('button', { name: 'Allow and connect Slack' }).waitFor()
    },
  },
  // The browser step is pending once, then done.
  'slack-connected': {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.context().route('https://slack.com/**', (route) => route.fulfill({ body: 'ok' }))
      await page.getByRole('tab', { name: 'Channels', exact: true }).click()
      await page.getByRole('button', { name: 'Connect Slack', exact: true }).click()
      await page.getByRole('button', { name: 'Allow and connect Slack' }).click()
      await page.getByText('Finish connecting in your browser.').waitFor()
      await page.getByRole('button', { name: 'Disconnect Slack' }).waitFor()
    },
  },
  // Opened from elsewhere (a link, a notification, a restart), the sidebar is on Channels with the channel marked.
  channel: {
    world: 'channels',
    path: '/channel/releases',
    run: async (page) => {
      await page.getByRole('log', { name: 'Messages' }).waitFor()
      await page.getByRole('tab', { name: /^Channels/, selected: true }).waitFor()
      await page.getByRole('navigation', { name: 'Sessions' }).locator('[aria-current]', { hasText: 'releases' }).waitFor()
      if (await page.getByRole('region', { name: 'Following' }).count()) throw new Error('Teammates’ sessions show among the channels')
    },
  },
  profile: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('button', { name: /^About / }).first().click()
      await page.getByRole('button', { name: 'Message', exact: true }).waitFor()
    },
  },
  'synced-message': {
    world: 'channels',
    path: '/channel/dm%2Fu_kit-u_sam',
    run: async (page) => {
      await page.route(/\/board\/dms$/, (route) => route.fulfill({ json: { dms: [{ path: 'dm/u_kit-u_sam', members: ['u_kit', 'u_sam'], synced: true }] } }))
      await page.reload()
      await page.getByText('Direct message synced with Slack').waitFor()
      const title = page.getByRole('heading', { name: 'Kit Moreno' })
      assert.ok(await title.evaluate((el) => el.scrollWidth <= el.clientWidth), 'the sync label cuts off the name')
      await page.getByRole('button', { name: 'Members, 2' }).click({ trial: true })
    },
  },
  'profile-message': {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('button', { name: /^About / }).first().click()
      await page.getByRole('button', { name: 'Message', exact: true }).click()
      await page.waitForURL(/channel\/dm/)
      await page.getByRole('textbox', { name: /Message/ }).waitFor()
    },
  },
  thread: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('button', { name: /repl(y|ies)$/ }).first().click()
      await page.getByRole('complementary', { name: 'Thread' }).waitFor()
    },
  },
  narrow: {
    world: 'channels',
    path: '/channel/general',
    size: [900, 640],
    run: async (page) => {
      await page.getByRole('button', { name: /repl(y|ies)$/ }).first().click()
      await page.getByRole('complementary', { name: 'Thread' }).waitFor()
    },
  },
  // Opened with the keyboard, the thread takes the focus; otherwise it stays on the conversation hidden under it.
  'thread-focus': {
    world: 'channels',
    path: '/channel/general',
    size: [900, 640],
    run: async (page) => {
      await page.getByRole('button', { name: /repl(y|ies)$/ }).first().focus()
      await page.keyboard.press('Enter')
      await page.getByRole('complementary', { name: 'Thread' }).waitFor()
      const focus = await page.evaluate(() => {
        const el = document.activeElement as HTMLElement | null
        const r = el?.getBoundingClientRect()
        const under = r && document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2)
        return { inside: !!el?.closest('aside[aria-label="Thread"]'), shown: !!under?.closest('aside[aria-label="Thread"]') }
      })
      if (!focus.inside || !focus.shown) throw new Error('Focus stays on the conversation behind the thread')
    },
  },
  nexus: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('button', { name: /repl(y|ies)$/ }).first().click()
      const thread = page.getByRole('complementary', { name: 'Thread' })
      await thread.getByRole('button', { name: 'Start session' }).click()
      const reply = thread.getByRole('textbox', { name: 'Reply' })
      await reply.pressSequentially('make the quick start shorter still')
      await reply.press('Enter')
      await thread.getByRole('button', { name: 'Open session' }).waitFor()
    },
  },
  private: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('button', { name: 'Ask Nexus privately' }).click()
      const pane = page.getByRole('complementary', { name: 'Ask Nexus privately' })
      await pane.getByRole('button', { name: 'Summarize' }).click()
      await pane.getByRole('button', { name: 'Ask Nexus', exact: true }).click()
      await pane.getByRole('button', { name: 'Add to message box' }).click()
      await page.getByRole('textbox', { name: 'Message #general' }).waitFor()
      await page.keyboard.press('Control+j')
      await pane.getByRole('button', { name: 'Add to message box' }).waitFor()
    },
  },
  mention: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('textbox', { name: 'Message #general' }).fill('Hi @ne')
      await page.getByRole('option', { name: /Nexus/ }).waitFor()
    },
  },
  // Picking the tab opens a channel, and the Work tab gives back New session.
  tab: {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('tab', { name: /^Channels/ }).click()
      await page.getByRole('log', { name: 'Messages' }).waitFor()
      await page.getByRole('tab', { name: 'Work', exact: true }).click()
      await page.getByRole('heading', { name: 'What should we build?' }).waitFor()
      await page.getByRole('tab', { name: /^Channels/ }).click()
      await page.getByRole('log', { name: 'Messages' }).waitFor()
    },
  },
  // What others posted since: the rows are marked, and the tab has its dot for the direct message.
  unread: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('tab', { name: /^Channels/ }).click()
      await page.getByRole('button', { name: /^Kit.*, unread$/ }).waitFor()
      await page.getByRole('button', { name: 'releases, unread' }).waitFor()
      await page.getByRole('tab', { name: 'Work', exact: true }).click()
      await page.getByRole('tab', { name: 'Channels, unread' }).waitFor()
      await page.getByRole('tab', { name: 'Channels, unread' }).click()
      await page.getByRole('button', { name: /^Kit/ }).click()
      await page.getByRole('tab', { name: 'Channels', exact: true }).waitFor()
    },
  },
  // Each tab gives back what it showed: the session on Work, the conversation last open on Channels.
  back: {
    world: 'channels',
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByRole('log').waitFor()
      await page.getByRole('tab', { name: /^Channels/ }).click()
      await page.getByRole('button', { name: /^website/ }).click()
      await page.getByRole('heading', { name: 'website' }).waitFor()
      await page.getByRole('tab', { name: 'Work', exact: true }).click()
      await page.getByRole('log').getByText('All 48 tests pass.').waitFor()
      await page.getByRole('tab', { name: /^Channels/ }).click()
      await page.getByRole('heading', { name: 'website' }).waitFor()
    },
  },
  resized: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('button', { name: /repl(y|ies)$/ }).first().click()
      const thread = page.getByRole('complementary', { name: 'Thread' })
      const edge = thread.getByRole('separator')
      const width = async () => (await thread.boundingBox())!.width
      const usual = await width()
      const from = (await edge.boundingBox())!
      await page.mouse.move(from.x + from.width / 2, 300)
      await page.mouse.down()
      await page.mouse.move(from.x - 120, 300, { steps: 6 })
      await page.mouse.up()
      const wide = await width()
      if (wide < usual + 100) throw new Error(`The drag gave ${wide} from ${usual}`)
      await edge.dblclick()
      if (Math.abs((await width()) - usual) > 1) throw new Error('A double click did not reset the width')
      await edge.focus()
      await page.keyboard.press('ArrowLeft')
    },
  },
  failed: {
    world: 'channels',
    refused: '500',
    path: '/channel/general',
    run: async (page) => {
      let refuse = true
      await page.route(/\/board\/messages$/, (route) => (refuse && route.request().method() === 'POST' ? route.fulfill({ status: 500, contentType: 'application/json', body: JSON.stringify({ error: { code: 'server_error', message: 'The board did not answer.' } }) }) : route.continue()))
      const box = page.getByRole('textbox', { name: 'Message #general' })
      await box.fill('These words are kept')
      await box.press('Enter')
      const failed = page.getByRole('log', { name: 'Messages' }).getByRole('alert')
      await failed.getByRole('button', { name: 'Retry' }).waitFor()
      await page.screenshot({ path: 'out/shots/channels/failed-kept.png' })
      // Each channel keeps its own draft.
      await box.fill('a draft of general')
      await page.getByRole('tab', { name: /^Channels/ }).click()
      await page.getByRole('button', { name: /^releases/ }).click()
      await page.getByRole('textbox', { name: 'Message #releases' }).waitFor()
      if (await page.getByRole('textbox', { name: 'Message #releases' }).inputValue()) throw new Error('The draft followed to another channel')
      await page.getByRole('button', { name: /^general/ }).click()
      if ((await box.inputValue()) !== 'a draft of general') throw new Error('The draft was lost')
      refuse = false
      await failed.getByRole('button', { name: 'Retry' }).click()
      await failed.waitFor({ state: 'detached' })
      await page.getByRole('log').getByText('These words are kept').waitFor()
    },
  },
  people: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('button', { name: /^Recent writers, / }).click()
      await page.getByRole('menu').or(page.getByRole('dialog')).first().waitFor()
    },
  },
  none: {
    world: 'channels',
    run: async (page) => {
      await page.route(/\/board\/(channels|dms)$/, (route) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ channels: [], dms: [] }) }))
      await page.getByRole('tab', { name: /^Channels/ }).click()
      await page.getByRole('main').getByText('No channels yet', { exact: true }).waitFor()
    },
  },
  direct: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('tab', { name: 'Channels', exact: true }).click()
      await page.getByRole('button', { name: /^Kit/ }).click()
      await page.getByRole('textbox', { name: /^Message Kit/ }).fill('Hi @a')
    },
  },
  'new-message': {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('tab', { name: 'Channels', exact: true }).click()
      await page.getByRole('button', { name: 'New direct message' }).click()
      await page.getByRole('dialog').waitFor()
    },
  },
  // Older messages, a file, formatting and a reaction, all against the fake Board.
  write: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('button', { name: 'Open earlier messages' }).click()
      await page.getByText('Standup note 1', { exact: true }).waitFor()
      await page.getByLabel('Files to attach').setInputFiles({ name: 'plan.txt', mimeType: 'text/plain', buffer: Buffer.from('ship it') })
      const box = page.getByRole('textbox', { name: 'Message #general' })
      await box.fill('the plan')
      await box.selectText()
      await page.getByRole('button', { name: 'Bold', exact: true }).click()
      await page.getByRole('button', { name: 'Send' }).click()
      await page.getByRole('log').getByRole('button', { name: /plan\.txt/ }).waitFor()
      const [saved] = await Promise.all([page.waitForEvent('download'), page.getByRole('log').getByRole('button', { name: /plan\.txt/ }).click()])
      if (saved.suggestedFilename() !== 'plan.txt') throw new Error('wrong file')
    },
  },
  search: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('button', { name: 'Search messages' }).click()
      await page.getByRole('textbox', { name: 'Search messages' }).fill('redirect')
      await page.keyboard.press('Enter')
      await page.getByRole('dialog').getByRole('button', { name: /login redirect/ }).waitFor()
    },
  },
  groups: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('tab', { name: 'Channels', exact: true }).click()
      await page.getByRole('button', { name: 'New channel group' }).click()
      await page.getByRole('textbox', { name: 'Group name' }).fill('Launch')
      await page.keyboard.press('Enter')
      await page.getByRole('button', { name: 'releases' }).click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Move to Launch' }).click()
      await page.getByRole('region', { name: 'Launch' }).getByRole('button', { name: /releases/ }).waitFor()
    },
  },
} satisfies Shots
