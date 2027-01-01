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

const showTools = async (page: Page) => {
  const more = page.getByRole('button', { name: 'More channel actions' })
  await more.or(page.getByRole('button', { name: /^(Members|Recent writers), / })).first().waitFor()
  if (await more.isVisible()) await more.click()
}

const previewSelf = async (page: Page) => {
  const box = page.getByRole('textbox', { name: 'Message #general' })
  await box.fill('Yes, the redirect shipped this morning.')
  await box.press('Enter')
  const log = page.getByRole('log', { name: 'Messages' })
  const author = log.getByRole('button', { name: 'About Sam Example' })
  await author.waitFor()
  // The pending row briefly sits below the confirmed post, moving the target as it goes away.
  await log.getByText('Sending…').waitFor({ state: 'hidden' })
  await author.hover()
  const card = page.getByRole('group', { name: 'Profile preview for Sam Example' })
  await card.getByText('Sam Example (you)').waitFor()
  await card.getByText(/local time/).waitFor()
  return card.getByRole('button', { name: 'Set status' })
}

const showChannels = async (page: Page) => {
  const sidebar = page.getByRole('button', { name: 'Show sidebar', exact: true })
  const channels = page.getByRole('tab', { name: /^Channels(?:, unread)?$/ })
  await sidebar.or(channels).first().waitFor()
  if (await sidebar.isVisible()) await sidebar.click()
  await channels.click()
}
const linked = async (page: Page) => {
  await page.context().route('https://slack.com/**', (route) => route.fulfill({ body: 'ok' }))
  await showChannels(page)
  await page.getByRole('button', { name: 'Connect Slack', exact: true }).click()
  await page.getByRole('button', { name: 'Allow and connect Slack' }).click()
  await page.getByText('Finish connecting in your browser.').waitFor()
  const disconnect = page.getByRole('button', { name: 'Disconnect Slack' })
  await disconnect.waitFor()
  return disconnect
}
const disconnect = (keyboard: boolean) => ({
  world: 'channels',
  path: '/channel/general',
  run: async (page: Page) => {
    const button = await linked(page)
    const destructive = await button.evaluate((el) => el.classList.contains('bg-destructive-fill'))
    if (keyboard) await button.press('Enter')
    else await button.click()
    await page.getByRole('button', { name: 'Allow and connect Slack' }).waitFor()
    assert.ok(destructive, 'Distinguish disconnect from connect')
  },
})

export default {
  notification: {
    world: 'channels-incoming',
    path: '/channel/general',
    run: async (page) => {
      const popup = page.getByRole('region', { name: /Notifications/ }).getByRole('listitem')
      await popup.getByText('Are you free at three?').waitFor()
      await popup.getByText('Kit Moreno').waitFor()
      await popup.hover()
      const composer = page.locator('[data-composer]')
      const box = await popup.boundingBox()
      assert.ok(box && box.y + box.height <= (await composer.boundingBox())!.y, 'The notification covers the message box')
    },
  },
  'open-notification': {
    world: 'channels-incoming',
    path: '/channel/general',
    run: async (page) => {
      const popup = page.getByRole('region', { name: /Notifications/ })
      await popup.getByRole('button', { name: 'Open' }).click()
      await page.getByRole('log', { name: 'Messages' }).locator('article[aria-current]').getByText('Are you free at three?').waitFor()
      await popup.getByRole('listitem').waitFor({ state: 'hidden' })
    },
  },
  actions: { world: 'channels', path: '/channel/general', run: actions },
  'actions-phone': { world: 'channels', path: '/channel/general', size: [390, 844], run: actions },
  // The consent, before any press.
  slack: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await showChannels(page)
      await page.getByRole('button', { name: 'Connect Slack', exact: true }).click()
      await page.getByRole('button', { name: 'Allow and connect Slack' }).waitFor()
    },
  },
  // The browser step is pending once, then done.
  'slack-connected': {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await linked(page)
      await page.getByText('Slack member ID: U1').waitFor()
    },
  },
  'disconnect-click': disconnect(false),
  'disconnect-key': disconnect(true),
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
      const author = page.getByRole('button', { name: 'About Ana Souza' }).last()
      await author.hover()
      const card = page.getByRole('group', { name: 'Profile preview for Ana Souza' })
      await card.waitFor()
      await author.press('Enter')
      const panel = page.getByRole('complementary', { name: 'Profile' })
      await card.waitFor({ state: 'hidden' })
      await panel.getByText('ana@example.com').waitFor()
      await panel.getByText(/Online/).waitFor()
      await panel.locator('img').waitFor()
      await page.keyboard.press('Escape')
      await panel.waitFor({ state: 'hidden' })
      await author.and(page.locator(':focus')).waitFor()
      await author.click()
      await panel.getByRole('button', { name: 'Message', exact: true }).waitFor()
    },
  },
  'profile-hover': {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      const composer = page.getByRole('textbox', { name: 'Message #general' })
      await composer.focus()
      const author = page.getByRole('button', { name: 'About Ana Souza' }).last()
      const card = page.getByRole('group', { name: 'Profile preview for Ana Souza' })
      await author.hover()
      await card.getByText('@ana').waitFor()
      await card.hover()
      assert.ok(await composer.evaluate((el) => el === document.activeElement))
      await page.mouse.move(10, 10)
      await card.waitFor({ state: 'hidden' })
      await page.locator('article[data-message=hello] button[aria-hidden=true]').first().hover()
      await card.getByText(/Online/).waitFor()
      await card.getByRole('button', { name: 'View profile' }).hover()
    },
  },
  'profile-self': {
    world: 'channels',
    path: '/channel/dm%2Fu_ana-u_sam',
    run: async (page) => {
      const members = page.getByRole('button', { name: 'Members, 2' })
      await members.click()
      await page.getByRole('button', { name: 'About Sam Example' }).click()
      const panel = page.getByRole('complementary', { name: 'Profile' })
      await panel.and(page.locator(':focus')).waitFor()
      await page.keyboard.press('Escape')
      await members.and(page.locator(':focus')).waitFor()
      await members.click()
      await page.getByRole('button', { name: 'About Sam Example' }).click()
      await panel.getByText(/local time/).waitFor()
      assert.equal(await panel.getByRole('button', { name: 'Message', exact: true }).count(), 0)
      await panel.getByRole('button', { name: 'Set status' }).click()
      await panel.getByRole('switch', { name: /Show when/ }).click()
      await panel.getByText('Hidden from teammates').waitFor()
      await panel.getByRole('button', { name: 'Done' }).click()
    },
  },
  'profile-self-hover': {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => (await previewSelf(page)).hover(),
  },
  'profile-edit': {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await (await previewSelf(page)).click()
      const panel = page.getByRole('complementary', { name: 'Profile' })
      await panel.getByRole('switch', { name: /Show when/ }).waitFor()
      await panel.getByRole('button', { name: 'Edit profile' }).click()
      await page.getByRole('textbox', { name: 'Title', exact: true }).waitFor()
    },
  },
  'profile-hover-message': {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('button', { name: 'About Kit Moreno' }).last().hover()
      const card = page.getByRole('group', { name: 'Profile preview for Kit Moreno' })
      await card.getByRole('button', { name: 'Message', exact: true }).click()
      await page.getByRole('textbox', { name: 'Message Kit Moreno' }).waitFor()
      await card.waitFor({ state: 'hidden' })
    },
  },
  'profile-phone': {
    world: 'channels',
    path: '/channel/dm%2Fu_kit-u_sam',
    size: [390, 844],
    run: async (page) => {
      await page.getByRole('heading', { name: 'Kit Moreno' }).getByRole('button').click()
      const panel = page.getByRole('complementary', { name: 'Profile' })
      await panel.getByText('Offline').waitFor()
      await panel.getByText('kit@example.com').waitFor()
      assert.ok(await panel.evaluate((el) => el.scrollWidth <= el.clientWidth))
    },
  },
  'profile-thread': {
    world: 'channels',
    path: '/channel/general?thread=hello',
    run: async (page) => {
      const thread = page.getByRole('complementary', { name: 'Thread' })
      await thread.getByRole('textbox', { name: 'Reply' }).fill('Hold this reply')
      await thread.getByRole('button', { name: 'About Kit Moreno' }).hover()
      await page.getByRole('button', { name: 'View profile' }).click()
      await page.getByRole('button', { name: 'Close profile' }).click()
      assert.equal(await thread.getByRole('textbox', { name: 'Reply' }).inputValue(), 'Hold this reply')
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
      await showTools(page)
      const members = page.getByRole('button', { name: 'Members, 2' })
      await members.click({ trial: true })
      await members.hover()
      await page.getByRole('tooltip', { name: 'Members' }).waitFor()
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
      await thread.getByRole('button', { name: 'Ask Nexus in thread' }).click()
      const reply = thread.getByRole('textbox', { name: 'Reply' })
      await reply.pressSequentially('make the quick start shorter still')
      await reply.press('Enter')
      await thread.getByText('I shortened the quick start to three steps.').waitFor()
      await thread.getByRole('button', { name: 'Reply to Nexus' }).click()
      await reply.pressSequentially('what changed?')
      await reply.press('Enter')
      await thread.getByText('I combined installation and setup.').waitFor()
      if (await page.getByText('Open session').count() || await thread.getByText('Thinking…').count()) throw new Error('The thread did not finish inline')
    },
  },
  'thread-retry': {
    refused: '503',
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      let offline = true
      let sent = 0
      await page.route(/\/board\/thread-sessions\/plan/, (route) => {
        const request = route.request()
        if (request.method() === 'POST') sent++
        if (offline && new URL(request.url()).searchParams.has('root')) return route.fulfill({ status: 503, json: {} })
        return route.continue()
      })
      await page.getByRole('button', { name: /repl(y|ies)$/ }).first().click()
      const thread = page.getByRole('complementary', { name: 'Thread' })
      const again = thread.getByRole('button', { name: 'Try again' })
      await again.waitFor()
      const start = thread.getByRole('button', { name: 'Ask Nexus in thread' })
      assert.equal(await start.count(), 0)
      offline = false
      await again.click()
      await start.waitFor()
      assert.equal(sent, 0)
    },
  },
  'thread-reader': {
    world: 'channels',
    path: '/channel/releases',
    run: async (page) => {
      await page.getByRole('button', { name: '1 reply' }).click()
      const thread = page.getByRole('complementary', { name: 'Thread' })
      const answer = thread.getByRole('article', { name: /^Nexus,/ }).filter({ hasText: 'The release includes a new search bar.' })
      await answer.getByText('Nexus', { exact: true }).waitFor()
      await answer.getByText('Agent', { exact: true }).waitFor({ state: 'hidden' })
      if (await answer.getByText('edited', { exact: true }).count()) throw new Error('Completing an answer must not look like a manual edit')
      await thread.getByRole('textbox', { name: 'Reply' }).fill('@nexus go on')
      await thread.getByText('Only the person who first asked Nexus can follow up.').waitFor()
      if (await thread.getByRole('button', { name: 'Send' }).isEnabled()) throw new Error('A reader can steer another person’s plan')
    },
  },
  'thread-commands': {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      const box = page.getByRole('textbox', { name: 'Message #general' })
      await page.getByRole('button', { name: 'Mention Nexus' }).waitFor()
      await box.fill('/model')
      await page.getByRole('option', { name: /GPT.5.Codex/i }).click()
      await box.fill('@nexus /effort high')
      const high = page.getByRole('option', { name: /^High$/i })
      await high.waitFor()
      assert.ok(await high.getAttribute('id'))
      assert.equal(await box.getAttribute('aria-activedescendant'), await high.getAttribute('id'))
      await box.press('Enter')
      if (await box.inputValue() !== '@nexus ') throw new Error('The effort command did not stay in the composer')
      await box.pressSequentially('summarize these changes')
      const requested = page.waitForRequest((request) => request.method() === 'POST' && request.url().endsWith('/thread-sessions/plan'))
      await box.press('Enter')
      const payload = (await requested).postDataJSON()
      if (payload.payer !== 'plan' || payload.choice?.model !== 'gpt-5-codex' || payload.choice?.effort !== 'high')
        throw new Error('The submitted request lost the selected model, effort or payer')
      const thread = page.getByRole('complementary', { name: 'Thread' })
      await thread.getByText('I shortened the quick start to three steps.').waitFor()
      if (await page.getByRole('log').getByText(/\/(model|effort)/).count()) throw new Error('Posted a local command')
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
      const draft = page.getByRole('textbox', { name: 'Message #general' })
      await draft.fill('A draft I want to keep')
      await pane.getByRole('button', { name: 'Replace draft' }).click()
      await page.getByRole('button', { name: 'Undo', exact: true }).click()
      if (await draft.inputValue() !== 'A draft I want to keep') throw new Error('Undo did not restore the draft')
      await page.keyboard.press('Control+j')
      await pane.getByRole('button', { name: 'Add to message box' }).click()
      await page.getByRole('textbox', { name: 'Message #general' }).waitFor()
      await page.keyboard.press('Control+j')
      await pane.getByRole('button', { name: 'Add to message box' }).waitFor()
    },
  },
  'mention-person': {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      const box = page.getByRole('textbox', { name: 'Message #general' })
      await box.fill('Hello @an')
      await page.getByRole('option', { name: /Ana Souza/ }).click()
      if (await box.inputValue() !== 'Hello @ana ') throw new Error('A mention was sent before the person asked')
      const sent = page.waitForRequest((request) => request.method() === 'POST' && request.url().endsWith('/board/messages'))
      await box.press('Enter')
      if ((await sent).postDataJSON().text !== 'Hello @[nexus:user:u_ana]') throw new Error('Mention lost its recipient')
      await page.getByRole('log', { name: 'Messages' }).getByRole('article').filter({ hasText: 'Hello @ana' }).waitFor()
    },
  },
  mention: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      const box = page.getByRole('textbox', { name: 'Message #general' })
      await box.fill('Hi @ne')
      const option = page.getByRole('option', { name: /Nexus/ })
      await option.waitFor()
      const active = await box.getAttribute('aria-activedescendant')
      assert.ok(active)
      assert.equal(active, await option.getAttribute('id'))
      assert.equal(await box.getAttribute('aria-controls'), await page.getByRole('listbox', { name: 'People' }).getAttribute('id'))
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
    world: 'channels-incoming',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('tab', { name: /^Channels/ }).click()
      await page.getByRole('button', { name: /^Kit.*, unread$/ }).waitFor()
      await page.getByRole('button', { name: 'releases, unread' }).waitFor()
      await page.getByRole('tab', { name: 'Work', exact: true }).click()
      await page.getByRole('tab', { name: 'Channels, unread' }).waitFor()
      await page.getByRole('tab', { name: 'Channels, unread' }).click()
      await page.getByRole('button', { name: /^Kit/ }).click()
      await page.getByRole('tab', { name: /^Channels(?:, unread)?$/ }).waitFor()
    },
  },
  'read-inbox': {
    world: 'channels-incoming',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('button', { name: 'releases, unread' }).waitFor()
      await page.getByRole('button', { name: 'Unread', exact: true }).click()
      const inbox = page.getByRole('list', { name: 'Unread' })
      await inbox.getByRole('listitem').first().getByText(/Kit Moreno/).first().waitFor()
      await page.getByRole('button', { name: 'Mark #releases as read' }).click()
      await page.getByRole('button', { name: 'Mark all as read' }).click()
      await page.getByText('You’re all caught up').waitFor()
    },
  },
  'thread-draft': {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('textbox', { name: 'Message #general' }).fill('A channel draft')
      await page.getByRole('button', { name: /repl(y|ies)$/ }).first().click()
      await page.getByRole('button', { name: 'Mute thread' }).click()
      await page.getByRole('textbox', { name: 'Reply' }).fill('A separate thread draft')
      await page.getByRole('button', { name: 'Close thread' }).click()
      await page.getByRole('button', { name: 'Drafts', exact: true }).click()
      await page.getByText('A separate thread draft').click()
      await page.getByRole('button', { name: 'Unmute thread' }).waitFor()
      if (await page.getByRole('textbox', { name: 'Reply' }).inputValue() !== 'A separate thread draft') throw new Error('Lost reply draft')
      if (await page.getByRole('textbox', { name: 'Message #general' }).inputValue() !== 'A channel draft') throw new Error('Lost channel draft')
      await page.getByRole('button', { name: 'Threads', exact: true }).click()
      await page.getByRole('list', { name: 'Threads' }).getByText('#general').first().waitFor()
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
      const writers = page.getByRole('button', { name: /^Recent writers, / })
      await showTools(page)
      const history = page.getByRole('button', { name: 'Open history in Slack' })
      await history.waitFor()
      assert.match(await history.innerText(), /History/)
      await writers.hover()
      await page.getByRole('tooltip', { name: 'Recent writers' }).waitFor()
      await writers.click()
      await page.getByText('Wrote here recently').waitFor()
    },
  },
  none: {
    world: 'channels-empty',
    path: '/channels',
    run: async (page) => {
      await page.getByRole('main').getByText('No channels yet', { exact: true }).waitFor()
    },
  },
  direct: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('tab', { name: /^Channels(?:, unread)?$/ }).click()
      await page.getByRole('button', { name: /^Kit/ }).click()
      await page.getByRole('textbox', { name: /^Message Kit/ }).fill('Hi @a')
    },
  },
  'new-message': {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('tab', { name: /^Channels(?:, unread)?$/ }).click()
      await page.getByRole('button', { name: 'New direct message' }).click()
      await page.getByRole('dialog').waitFor()
    },
  },
  // Make the two small attachments in this browser, using its own codecs.
  media: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      let downloaded = false
      page.on('download', () => { downloaded = true })
      const box = page.getByRole('textbox', { name: 'Message #general' })
      await box.waitFor()
      const { png, webm } = await page.evaluate(async () => {
        const canvas = document.createElement('canvas')
        canvas.width = 800
        canvas.height = 440
        const context = canvas.getContext('2d')!
        context.fillStyle = '#152221'
        context.fillRect(0, 0, 800, 440)
        context.fillStyle = '#d4eee4'
        context.font = 'bold 32px sans-serif'
        context.fillText('Weekly signups', 48, 64)
        context.fillStyle = '#7bd6b8'
        for (const [i, height] of [120, 95, 155, 212, 173, 260, 285].entries()) context.fillRect(48 + i * 103, 390 - height, 82, height)
        const png = canvas.toDataURL().split(',')[1]!
        const stream = canvas.captureStream(20)
        const recording = new MediaRecorder(stream, { mimeType: 'video/webm' })
        const data = new Promise<Blob>((done) => { recording.ondataavailable = (event) => done(event.data) })
        recording.start()
        for (let i = 0; i < 12; i++) {
          context.fillStyle = '#152221'
          context.fillRect(666, 80, 82, 310)
          context.fillStyle = '#7bd6b8'
          const height = 100 + 16 * i
          context.fillRect(666, 390 - height, 82, height)
          await new Promise((go) => setTimeout(go, 60))
        }
        recording.stop()
        const webm = Array.from(new Uint8Array(await (await data).arrayBuffer()))
        stream.getTracks().forEach((track) => track.stop())
        return { png, webm }
      })
      await page.getByLabel('Files to attach').setInputFiles([
        { name: 'Signups.png', mimeType: 'image/png', buffer: Buffer.from(png, 'base64') },
        { name: 'Growth.webm', mimeType: 'video/webm', buffer: Buffer.from(webm) },
      ])
      await box.fill('The numbers are in.')
      await page.getByRole('button', { name: 'Send', exact: true }).click()
      const view = page.getByRole('button', { name: 'View Signups.png' })
      await view.locator('img').waitFor()
      await view.click()
      const dialog = page.getByRole('dialog')
      await dialog.getByRole('button', { name: 'Zoom in' }).click()
      await dialog.getByText('2×').waitFor()
      await dialog.getByRole('button', { name: 'Next attachment' }).click()
      await page.waitForFunction(() => (document.querySelector('video')?.currentTime ?? 0) > 0)
      await page.keyboard.press('Escape')
      await dialog.waitFor({ state: 'detached' })
      await page.locator('video').waitFor({ state: 'detached' })
      if (downloaded) throw new Error('Preview started a download')
      await view.click()
      await dialog.getByAltText('Signups.png').evaluate((image) => (image as HTMLImageElement).decode())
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
      await page.getByRole('button', { name: 'Formatting', exact: true }).click()
      await page.getByRole('button', { name: 'Bold', exact: true }).click()
      await page.getByRole('button', { name: 'Send' }).click()
      await page.getByRole('log').getByRole('button', { name: /plan\.txt/ }).waitFor()
      const [saved] = await Promise.all([page.waitForEvent('download'), page.getByRole('log').getByRole('button', { name: /plan\.txt/ }).click()])
      if (saved.suggestedFilename() !== 'plan.txt') throw new Error('wrong file')
    },
  },
  search: {
    refused: '503',
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('button', { name: 'Search messages' }).click()
      let offline = true
      await page.route(/\/board\/search\?/, (route) => offline ? route.fulfill({ status: 503, json: {} }) : route.continue())
      const box = page.getByRole('textbox', { name: 'Search messages' })
      await box.fill('redirect')
      await box.press('Enter')
      await page.getByText('Couldn’t search this workspace. Try again.').waitFor()
      offline = false
      await box.press('Enter')
      await page.getByRole('dialog').getByRole('button', { name: /login redirect/ }).waitFor()
    },
  },
  groups: {
    world: 'channels',
    path: '/channel/general',
    run: async (page) => {
      await page.getByRole('tab', { name: /^Channels(?:, unread)?$/ }).click()
      await page.getByRole('button', { name: 'New channel group' }).click()
      await page.getByRole('textbox', { name: 'Group name' }).fill('Launch')
      await page.keyboard.press('Enter')
      await page.getByRole('button', { name: 'releases' }).click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Move to Launch' }).click()
      await page.getByRole('region', { name: 'Launch' }).getByRole('button', { name: /releases/ }).waitFor()
    },
  },
} satisfies Shots
