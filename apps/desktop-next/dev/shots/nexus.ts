import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// A session with Nexus, the person's own agent. `nexus` is the world of a service that can do the least: one conversation, and the
// service's list answers 404. `nexus-many` has every switch on.

/** Nexus has a page of its own with its message box. It is no place that a session runs in. */
const openNexus = async (page: Page) => {
  const show = page.getByRole('button', { name: 'Show sidebar', exact: true })
  const nexus = page.getByRole('region', { name: 'Bots' }).getByRole('button', { name: /^Nexus/ }).first()
  await show.or(nexus).first().waitFor()
  if (await show.isVisible()) await show.click()
  await nexus.click()
  await page.locator('[placeholder="Message Nexus"]:visible').waitFor()
}
const bots = (page: Page) => page.getByRole('region', { name: 'Bots' })
export const ask = async (page: Page, text: string) => {
  await openNexus(page)
  await page.getByRole('textbox').first().fill(text)
  await page.getByRole('textbox').first().press('Enter')
  await page.waitForURL(/#\/session\/(?!new_)/)
}
/** Archives the open session from its menu, and opens Archived in the sidebar. */
const archiveOpen = async (page: Page) => {
  await page.getByRole('button', { name: 'Session options' }).click()
  await page.getByRole('menuitem', { name: /^Archive/ }).click()
  await page.getByText('Archived “').waitFor()
  const archived = page.getByRole('button', { name: /^Archived/ })
  if ((await archived.getAttribute('aria-expanded')) !== 'true') await archived.click()
  await page.waitForTimeout(600)
}
/** The list answers 404 there, and what is off (alerts, the morning brief) 503. */
const one = { world: 'nexus', refused: 'the server responded with a status of' }
const settings = one
const accounts = (then?: (page: Page) => Promise<unknown>) => ({
  world: 'tools',
  path: '/settings?section=assistant',
  run: async (page: Page) => {
    await page.getByRole('region', { name: 'Connected accounts' }).getByText('Yours').first().waitFor()
    await page.locator('[data-anchor=privacy]').evaluate((one) => one.scrollIntoView())
    await then?.(page)
  },
})
const importing = async (page: Page) => {
  await page.getByRole('button', { name: 'Import', exact: true }).click()
  await page.getByRole('textbox', { name: 'Answer' }).waitFor()
}

const openVault = async (page: Page) => {
  await page.getByRole('button', { name: 'Passwords and payment methods', exact: true }).click()
  await page.getByText('Use Blue Air on blueair.example').waitFor()
}

const askEach = (keyboard: boolean) => ({
  world: 'nexus-many',
  path: '/settings?section=assistant',
  run: async (page: Page) => {
    await openVault(page)
    const ask = page.getByRole('button', { name: 'Ask each time for Rail Portugal' })
    const revoke = page.getByRole('button', { name: 'Revoke Rail Portugal' })
    const edge = (button: HTMLElement | SVGElement) => getComputedStyle(button).boxShadow
    const same = (await ask.evaluate(edge)) === (await revoke.evaluate(edge))
    if (keyboard) await ask.press('Enter')
    else await ask.click()
    await page.getByText('Nexus asks each time for Rail Portugal.').first().waitFor()
    await ask.waitFor({ state: 'hidden' })
    await revoke.waitFor()
    assert.ok(same, 'Show both login actions as buttons')
  },
})

const meetings = (limited: boolean) => ({
  world: 'nexus-many',
  path: '/settings?section=account',
  run: async (page: Page) => {
    await page.route('**/v1/meetings/settings', (route) => route.fulfill({ json: {
      autoJoin: 'off', externalGuests: 'allowed', effective: { externalGuests: limited ? 'internal_only' : 'allowed' },
    } }))
    await page.evaluate(() => (location.hash = '#/settings?section=assistant'))
    const guests = page.getByRole('combobox', { name: 'Meetings with outside guests' })
    await guests.scrollIntoViewIfNeeded()
    assert.equal(await guests.innerText(), limited ? 'Internal only' : 'Allowed')
    assert.equal(await guests.isDisabled(), limited)
  },
})
const answeredLate = (answer: 'Approve' | 'Decline', by: 'mouse' | 'keyboard') => ({
  world: 'nexus-many',
  path: '/settings?section=assistant',
  refused: '410',
  run: async (page: Page) => {
    await openVault(page)
    const message = 'That request is no longer waiting. Ask Nexus again.'
    await page.route('**/v1/agent/vault', async (route) => {
      const response = await route.fetch()
      await route.fulfill({ response, json: { ...(await response.json()), asks: [] } })
    })
    await page.route(`**/v1/agent/vault/asks/*/${answer.toLowerCase()}`, (route) => route.fulfill({ status: 410, json: { error: { code: 'ask_gone', message } } }))
    const button = page.getByRole('button', { name: `${answer} Blue Air on blueair.example` })
    // Give the request time to accept a deliberate answer.
    await page.waitForTimeout(700)
    if (by === 'mouse') await button.click()
    else await button.press('Enter')
    await button.waitFor({ state: 'detached' })
    await page.getByText(message).first().waitFor({ timeout: 2000 })
  },
})

/** The row of Nexus with its sessions, and the list of no project, which holds none of them. */
const listed = async (page: Page, count: number) => {
  const rows = bots(page).locator('[data-session]')
  await rows.nth(count - 1).waitFor()
  assert.equal(await rows.count(), count, 'sessions under Nexus')
  assert.equal(await page.getByRole('region', { name: 'No project' }).getByRole('button', { name: /^Find a train/ }).count(), 0, 'a session with Nexus is under No project')
}

export default {
  chats: {
    world: 'nexus-chats',
    path: '/',
    run: async (page) => {
      await listed(page, 3)
      await bots(page).getByRole('button', { name: 'Show 2 more' }).click()
      await listed(page, 5)
      const chat = bots(page).getByRole('button', { name: /^Find a train/ })
      await chat.click({ button: 'right' })
      await page.getByRole('menuitem', { name: /^Delete…/ }).waitFor()
      await page.keyboard.press('Escape')
      await bots(page).getByRole('button', { name: 'Nexus', exact: true }).hover()
    },
  },
  'chats-folded': {
    world: 'nexus-chats',
    path: '/',
    run: async (page) => {
      await listed(page, 3)
      await ask(page, 'email Ana that the review moves to Friday')
      await page.getByRole('button', { name: /^Allow\b(?! always)/ }).waitFor()
      await page.evaluate(() => void (location.hash = '#/'))
      await bots(page).getByRole('button', { name: 'Nexus', exact: true }).hover()
      await bots(page).getByRole('button', { name: 'Hide sessions with Nexus' }).click()
      await bots(page).getByRole('button', { name: 'Nexus, needs input' }).waitFor()
      await page.getByRole('button', { name: 'Needs input 4' }).waitFor()
      await page.mouse.move(700, 400)
      await page.evaluate(() => (document.activeElement as HTMLElement).blur())
    },
  },
  'chats-none': { ...one, path: '/', run: async (page) => (await bots(page).getByRole('button', { name: 'Nexus', exact: true }).hover(), assert.equal(await bots(page).getByRole('button', { name: /sessions with Nexus/ }).count(), 0, 'a chevron with nothing under it')) },
  'chats-narrow': { world: 'nexus-chats', path: '/', settings: { sidebarWidth: 264 }, size: [900, 700], run: async (page) => (await listed(page, 3), await bots(page).getByRole('button', { name: /^Compare the three/ }).hover()) },
  place: {
    ...one,
    run: async (page) => {
      await page.locator('main').getByRole('button', { name: 'docs', exact: true }).click()
      await page.getByRole('option', { name: 'No project' }).or(page.getByRole('menuitemcheckbox', { name: 'No project' })).first().click()
      await page.locator('main').getByRole('button', { name: 'Local', exact: true }).or(page.locator('main').getByRole('button', { name: 'Cloud' })).first().click()
      await page.getByRole('menuitemcheckbox', { name: 'Cloud' }).waitFor()
      assert.equal(await page.getByRole('menuitemcheckbox', { name: /^Nexus/ }).count(), 0, 'Nexus is offered as a place')
    },
  },
  answer: { ...one, run: async (page) => (await ask(page, 'What is left today?'), await page.getByRole('button', { name: 'Draft an answer to Kim' }).waitFor()) },
  model: {
    ...one,
    run: async (page) => {
      await openNexus(page)
      await page.getByRole('button', { name: 'Model: Auto' }).click()
      await page.getByRole('menuitemcheckbox', { name: /^Best/ }).waitFor()
    },
  },
  commands: { ...one, run: async (page) => (await openNexus(page), await page.getByRole('textbox').first().pressSequentially('/'), await page.getByRole('option', { name: /remember/ }).waitFor()) },
  mentions: { ...one, run: async (page) => (await openNexus(page), await page.getByRole('textbox').first().pressSequentially('What does @'), await page.getByRole('option', { name: /Kim Lee/ }).waitFor()) },
  mentioned: {
    ...one,
    run: async (page) => {
      await openNexus(page)
      const box = page.getByRole('textbox').first()
      await box.pressSequentially('What does @le')
      await page.getByRole('option', { name: /Kim Lee/ }).click()
      await box.pressSequentially('want?')
      await box.press('Enter')
      await page.getByText('I read Kim Lee.').waitFor()
    },
  },
  // Neither the service nor today's app takes a file there.
  'file-dropped': {
    ...one,
    run: async (page) => {
      await openNexus(page)
      const given = await page.evaluateHandle(() => {
        const data = new DataTransfer()
        data.items.add(new File(['x'], 'plan.pdf', { type: 'application/pdf' }))
        return data
      })
      await page.locator('main').dispatchEvent('drop', { dataTransfer: given })
      await page.getByText('Nexus takes no files').first().waitFor()
    },
  },
  // A session with Nexus says nothing about the next one: New session is for an agent and a project.
  again: {
    ...one,
    run: async (page) => {
      await ask(page, 'What is left today?')
      await page.getByRole('button', { name: 'Draft an answer to Kim' }).waitFor()
      await page.getByRole('button', { name: 'New session', exact: true }).first().click()
      await page.getByRole('heading', { name: 'What should we build?' }).waitFor()
      assert.equal(await page.locator('[placeholder="Message Nexus"]:visible').count(), 0)
    },
  },
  works: { ...one, run: async (page) => (await ask(page, 'What is left today?'), await page.getByText('Reading your calendar').waitFor()) },
  write: { ...one, run: async (page) => (await ask(page, 'email Ana that the review moves to Friday'), await page.getByRole('button', { name: /^Allow\b(?! always)/ }).waitFor()) },
  'write-narrow': { ...one, size: [420, 760], run: async (page) => (await ask(page, 'email Ana that the review moves to Friday'), await page.getByRole('button', { name: /^Allow\b(?! always)/ }).waitFor()) },
  edit: {
    ...one,
    run: async (page) => {
      await ask(page, 'email Ana that the review moves to Friday')
      await page.getByRole('button', { name: 'Edit', exact: true }).click()
      await page.getByRole('textbox', { name: 'Message', exact: true }).waitFor()
    },
  },
  held: {
    ...one,
    run: async (page) => {
      await ask(page, 'email Ana that the review moves to Friday')
      const allow = page.getByRole('button', { name: /^Allow\b(?! always)/ })
      await allow.waitFor()
      // A card that just came up takes no press.
      await page.waitForTimeout(1200)
      await allow.click()
      await page.getByRole('button', { name: 'Undo' }).waitFor()
    },
  },
  purchase: { ...one, run: async (page) => (await ask(page, 'buy three Figma seats'), await page.getByRole('button', { name: 'Review in browser' }).waitFor()) },
  remembered: { ...one, run: async (page) => (await ask(page, 'remember that I like short answers'), await page.getByText('Saved to memory').waitFor()) },
  connect: { ...one, run: async (page) => (await ask(page, 'connect my calendar'), await page.getByRole('button', { name: 'Connect Google Calendar' }).waitFor()) },
  session: { ...one, run: async (page) => (await ask(page, 'fix the flaky sync test'), await page.getByText('Fix the flaky sync test').first().waitFor()) },
  'text-ask': { ...one, run: async (page) => (await ask(page, 'text Ana that the demo works'), await page.getByRole('button', { name: 'Find in contacts' }).waitFor()) },
  text: {
    ...one,
    run: async (page) => {
      await ask(page, 'text Ana that the demo works')
      await page.getByRole('button', { name: 'Find in contacts' }).click()
      await page.getByRole('button', { name: /mobile/ }).click()
      await page.getByRole('button', { name: 'Open in Messages' }).waitFor()
    },
  },
  'text-invite': {
    ...one,
    run: async (page) => {
      await ask(page, 'invite Lee')
      await page.getByRole('button', { name: 'Find in contacts' }).click()
      await page.getByText('/r/').waitFor()
    },
  },
  // Where Nexus keeps its sessions, one goes for good, and only after the service's yes.
  delete: {
    world: 'nexus-many',
    path: '/session/c-trip',
    run: async (page) => {
      await page.getByText('The 8:39 from Lisbon').first().waitFor()
      await page.getByRole('textbox').first().evaluate((box: HTMLElement) => box.blur())
      await page.keyboard.press('ControlOrMeta+Backspace')
      await page.getByRole('dialog').getByText('The session and its history are deleted.').waitFor()
    },
  },
  deleted: {
    world: 'nexus-many',
    path: '/session/c-trip',
    run: async (page) => {
      await page.getByText('The 8:39 from Lisbon').first().waitFor()
      await page.getByRole('textbox').first().evaluate((box: HTMLElement) => box.blur())
      await page.keyboard.press('ControlOrMeta+Backspace')
      await page.getByRole('dialog').getByRole('button', { name: 'Delete', exact: true }).click()
      await page.getByRole('heading', { name: 'What should we build?' }).waitFor()
      assert.equal(await page.getByText('Find a train to Porto').count(), 0, 'the deleted session is still in a list')
    },
  },
  // As in a service without a list: the session just archived can be restored, and nothing speaks of an error or offers Delete.
  'archived-today': {
    ...one,
    run: async (page) => {
      await ask(page, 'What is left today?')
      await page.getByRole('button', { name: 'Draft an answer to Kim' }).waitFor()
      await archiveOpen(page)
      await page.getByText('What is left today?', { exact: true }).first().click()
      await page.getByText('This session is archived.').waitFor()
      await page.getByRole('button', { name: 'Restore' }).waitFor()
      assert.equal(await page.getByRole('alert').count(), 0, 'an error shows')
      assert.equal(await page.getByRole('button', { name: /^Delete/ }).count(), 0, 'a Delete button shows, and the service cannot do it')
    },
  },
  // Where Nexus keeps its sessions, the archived one has another id. It stands there once, and can be deleted.
  'archive-kept': {
    world: 'nexus-many',
    path: '/session/c-trip',
    run: async (page) => {
      await page.getByText('The 8:39 from Lisbon').first().waitFor()
      await archiveOpen(page)
      const rows = page.locator('a, button, [role=link]').filter({ hasText: /^Find a train to Porto/ })
      await rows.first().waitFor()
      assert.equal(await rows.count(), 1, 'the archived session does not stand there exactly once')
      await rows.first().click()
      await page.getByText('This session is archived.').waitFor()
      await page.locator('main').getByRole('button', { name: 'Delete…' }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Delete', exact: true }).click()
      await page.getByRole('dialog').waitFor({ state: 'hidden' })
      await rows.first().waitFor({ state: 'detached' })
    },
  },
  // Nexus can't bring one back, so Delete stands where Restore would.
  archived: {
    world: 'nexus-archived',
    path: '/session/conv_trip',
    run: async (page) => {
      await page.getByText('The 8:39 from Lisbon').first().waitFor()
      await page.getByText('This session is archived.').waitFor()
      await page.getByRole('button', { name: 'Delete…' }).waitFor()
      assert.equal(await page.getByRole('button', { name: 'Restore' }).count(), 0, 'Restore is offered, and Nexus cannot do it')
      await page.getByRole('button', { name: /^Archived/ }).click()
      await page.getByText('Find a train to Porto').nth(1).waitFor()
    },
  },
  page: { world: 'nexus-many', path: '/nexus', run: async (page) => (await page.getByText('Kim still waits').waitFor(), await page.locator('main').getByRole('button', { name: /^Find a train/ }).waitFor()) },
  'page-narrow': { world: 'nexus-many', path: '/nexus', size: [560, 800], run: async (page) => (await page.getByText('Kim still waits').waitFor(), await page.getByRole('button', { name: 'More for Nexus' }).click(), await page.getByRole('menuitem', { name: 'Memory' }).waitFor()) },
  schedules: { world: 'nexus-routines', path: '/nexus', run: (page) => page.getByRole('region', { name: 'Schedules' }).getByText('Last run failed').waitFor() },
  'schedules-phone': { world: 'nexus-routines', path: '/nexus', size: [390, 844], run: (page) => page.getByRole('region', { name: 'Schedules' }).getByText('Last run failed').waitFor() },
  schedule: { world: 'nexus-routines', path: '/nexus?routine=r2', run: (page) => page.getByText('Kim left one comment').waitFor() },
  'schedule-phone': { world: 'nexus-routines', path: '/nexus?routine=r2', size: [390, 844], run: (page) => page.getByText('Kim left one comment').waitFor() },
  // Offered, kept once, and its first run comes in by itself. Then it goes for good.
  'schedule-offer': { world: 'nexus-routines', run: async (page) => (await ask(page, 'every morning, summarize what my PRs need'), await page.getByRole('button', { name: 'Keep', exact: true }).waitFor()) },
  'schedule-kept': {
    world: 'nexus-routines',
    run: async (page) => {
      await ask(page, 'every morning, summarize what my PRs need')
      await page.getByRole('button', { name: 'Keep', exact: true }).click()
      await page.getByText('Schedule on').waitFor()
      assert.equal(await page.getByRole('button', { name: 'Keep', exact: true }).count(), 0, 'it can be kept twice')
    },
  },
  'schedule-first-run': {
    world: 'nexus-routines',
    run: async (page) => {
      await ask(page, 'every morning, summarize what my PRs need')
      await page.getByRole('button', { name: 'Keep', exact: true }).click()
      await page.getByRole('button', { name: 'Open', exact: true }).click()
      await page.getByText('The first run is in progress').waitFor()
      await page.getByText('one open comment').waitFor()
    },
  },
  'schedule-deleted': {
    world: 'nexus-routines',
    path: '/nexus?routine=r2',
    run: async (page) => {
      await page.getByRole('button', { name: 'Delete', exact: true }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Delete', exact: true }).click()
      const rows = page.getByRole('region', { name: 'Schedules' })
      await rows.getByText('List new customer emails').waitFor()
      assert.equal(await rows.getByText('Summarize what my PRs need').count(), 0, 'the deleted schedule is still listed')
    },
  },
  'page-no-brief': {
    ...one,
    world: 'nexus-met',
    path: '/nexus',
    run: async (page) => {
      await page.getByRole('button', { name: 'What is on my calendar tomorrow?' }).waitFor()
      for (const part of ['Morning brief', 'Recent sessions']) assert.equal(await page.locator('main').getByText(part).count(), 0, `${part} is there with nothing in it`)
      const top = async () => (await page.locator('main [data-shell]').boundingBox())!.y
      const here = await top()
      await page.evaluate(() => void (location.hash = '#/'))
      await page.getByRole('heading', { name: 'What should we build?' }).waitFor()
      assert.ok(Math.abs(here - (await top())) < 4, `the box is at ${here}, and at ${await top()} in a new session`)
      await page.evaluate(() => void (location.hash = '#/nexus'))
      await page.getByRole('button', { name: 'What is on my calendar tomorrow?' }).waitFor()
    },
  },
  'page-no-brief-narrow': { ...one, world: 'nexus-met', path: '/nexus', size: [720, 480], run: (page) => page.getByRole('button', { name: 'What is on my calendar tomorrow?' }).waitFor() },
  // The organization has no calendar, mail or Notion: nothing that needs one is suggested.
  'ideas-no-connector': {
    ...one,
    world: 'nexus-met',
    path: '/nexus',
    run: async (page) => {
      await page.route('**/v1/connectors', async (route) => {
        const answer = await route.fetch()
        const body = (await answer.json()) as { connectors: { name: string }[] }
        const off = ['google-calendar', 'gmail', 'notion']
        await route.fulfill({ response: answer, json: { ...body, connectors: body.connectors.map((one) => (off.includes(one.name) ? { ...one, offered: false, usable: false } : one)) } })
      })
      await page.reload()
      await page.getByRole('button', { name: 'List my open Linear issues' }).waitFor()
      assert.equal(await page.getByRole('button', { name: 'What is on my calendar tomorrow?' }).count(), 0, 'It suggests the calendar, which nobody can use here')
      await page.getByRole('button', { name: 'More ideas' }).click()
      await page.getByText('Check its memory').waitFor()
      for (const title of ['Prepare a meeting', 'Sort my inbox', 'Find a document']) assert.equal(await page.getByText(title).count(), 0, `${title} is suggested, and nobody can use its connector here`)
    },
  },
  // It was there on the last start, and its service does not answer now.
  'page-away': {
    ...one,
    world: 'nexus-met',
    path: '/nexus',
    refused: 'Failed to load resource',
    run: async (page) => {
      await page.getByRole('button', { name: 'More ideas' }).waitFor()
      await page.route('**/v1/agent/**', (route) => route.abort())
      await page.evaluate(() => sessionStorage.setItem('keeps', '1'))
      await page.reload()
      await page.getByText("Nexus can't be reached right now.").waitFor()
      assert.equal(await page.getByRole('button', { name: /ideas$/ }).count(), 0)
    },
  },
  'page-first-time': {
    ...one,
    path: '/nexus',
    run: async (page) => {
      await page.getByRole('button', { name: 'Which issues wait for me?' }).click()
      assert.equal(await page.getByRole('textbox').first().inputValue(), 'Which issues wait for me?')
      assert.equal(await page.locator('main').getByRole('button', { name: /ideas$/ }).count(), 0)
    },
  },
  'page-paused': {
    world: 'nexus-paused',
    path: '/nexus',
    run: async (page) => {
      await bots(page).getByRole('button', { name: 'Nexus, paused' }).waitFor()
      await page.getByText('Nexus is paused.').waitFor()
      await page.getByText('Kim still waits').waitFor()
    },
  },
  // Resumed in one place, it runs in all of them.
  'page-resumed': {
    world: 'nexus-paused',
    path: '/nexus',
    run: async (page) => {
      await page.getByRole('status').getByRole('button', { name: 'Resume' }).click()
      await bots(page).getByRole('button', { name: 'Nexus', exact: true }).waitFor()
      await page.locator('header').getByRole('button', { name: 'Pause' }).waitFor()
    },
  },
  // What is asked there is a session like any other, and stands once in the sidebar.
  'page-asked': {
    ...one,
    world: 'nexus-met',
    path: '/nexus',
    run: async (page) => {
      const box = page.getByRole('textbox').first()
      await box.fill('What is left today?')
      await box.press('Enter')
      await page.waitForURL(/#\/session\/(?!new_)/)
      await page.getByRole('button', { name: 'Draft an answer to Kim' }).waitFor()
      assert.equal(await page.getByRole('navigation', { name: 'Sessions' }).getByRole('button', { name: /^What is left today/ }).count(), 1)
    },
  },
  ideas: { ...one, world: 'nexus-met', path: '/nexus', run: async (page) => (await page.getByRole('button', { name: 'More ideas' }).click(), await page.getByText('Connect an account').waitFor()) },
  // The first row, and its menu: neither Rename nor Delete.
  row: {
    world: 'bots',
    run: async (page) => {
      const first = bots(page).getByRole('button', { name: /^(Nexus|Triage|Shepherd|Docs)/ }).first()
      await bots(page).getByRole('button', { name: /^Triage/ }).waitFor()
      assert.match((await first.getAttribute('aria-label')) ?? '', /^Nexus/)
      await first.click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Pause' }).waitFor()
      assert.deepEqual(await page.getByRole('menuitem').allTextContents(), ['Pause', 'Permissions', 'Memory'])
    },
  },
  'row-no-bots': {
    world: 'nexus-no-bots',
    run: async (page) => {
      await bots(page).getByRole('button', { name: 'Nexus', exact: true }).waitFor()
      assert.equal(await bots(page).getByRole('button', { name: 'New bot' }).count(), 0)
    },
  },
  search: {
    world: 'nexus-many',
    run: async (page) => {
      await bots(page).getByRole('button', { name: 'Nexus', exact: true }).waitFor()
      for (const words of ['nexus', 'brief', 'assistant']) {
        await page.keyboard.press('Control+k')
        await page.getByRole('combobox', { name: 'Search or jump to' }).fill(words)
        await page.getByRole('listbox', { name: 'Results' }).getByRole('option', { name: /^Nexus/ }).first().waitFor()
        if (words !== 'assistant') await page.keyboard.press('Escape')
      }
    },
  },
  'keys-open': {
    world: 'nexus-many',
    run: async (page) => {
      await bots(page).getByRole('button', { name: 'Nexus', exact: true }).waitFor()
      await page.keyboard.press('Control+j')
      await page.waitForURL(/#\/nexus/)
      await page.getByText('Kim still waits').waitFor()
    },
  },
  started: { ...one, run: async (page) => (await ask(page, 'start a session for the sync test'), await page.getByRole('button', { name: 'Take over' }).waitFor()) },
  'taken-over': {
    ...one,
    run: async (page) => {
      await ask(page, 'start a session for the sync test')
      await page.getByRole('button', { name: 'Take over' }).click()
      // The card names it too: only the address says that its session is open.
      await page.waitForURL(/cs_sync/)
      await page.keyboard.press('ControlOrMeta+[')
      await page.getByRole('button', { name: 'Hand back to Nexus' }).waitFor()
    },
  },
  many: { world: 'nexus-many', run: async (page) => (await page.getByText('What did Kim ask for?').first().click(), await page.getByText('Kim asked for the numbers').waitFor()) },
  'page-personal': { ...one, world: 'nexus-personal', path: '/nexus', run: async (page) => (await page.getByText('Nexus can read').waitFor()) },
  'permissions-personal': { ...settings, world: 'nexus-personal', path: '/settings?section=assistant', run: (page) => page.getByText('The most is $200').waitFor() },
  permissions: {
    ...settings,
    path: '/settings?section=assistant',
    run: async (page) => {
      await page.getByText('Always allowed').waitFor()
      const locked = page.locator('main label:has(input[type=radio][disabled])').first()
      assert.equal(await locked.evaluate((el) => getComputedStyle(el).opacity), '1', 'Keep the reason for a locked option readable')
    },
  },
  memory: { ...one, path: '/settings?section=memory', run: (page) => page.getByText('Aisle seat').waitFor() },
  'permissions-narrow': { ...settings, size: [560, 900], path: '/settings?section=assistant', run: (page) => page.getByText('Always allowed').waitFor() },
  'permissions-end': { ...settings, path: '/settings?section=assistant', run: async (page) => (await page.getByText('Ends your agent links').waitFor(), await page.getByText('Passwords and payment methods').first().scrollIntoViewIfNeeded()) },
  accounts: accounts(),
  'accounts-narrow': { ...accounts(), size: [560, 900] },
  'account-open': accounts(async (page) => {
    await page.getByRole('button', { name: 'GitHub acme', exact: true }).click()
    await page.getByRole('dialog', { name: 'GitHub' }).getByRole('region', { name: 'Without asking' }).getByText('Read a repository').waitFor()
  }),
  // A service that has no list here: each action is told by its own words.
  'account-unlisted': {
    ...one,
    path: '/settings?section=assistant',
    run: async (page) => {
      await page.getByRole('button', { name: /^Gmail/ }).click()
      await page.getByRole('dialog', { name: 'Gmail' }).getByRole('region', { name: 'Off' }).getByText('Delete a message').waitFor()
    },
  },
  'account-unread': accounts(async (page) => {
    await page.getByRole('button', { name: /^Sentry/ }).click()
    const drawer = page.getByRole('dialog', { name: 'Sentry' })
    await drawer.waitFor()
    if ((await drawer.innerText()).includes('did not answer')) throw new Error('The drawer shows the raw service message')
    await drawer.getByRole('button', { name: 'Try again' }).waitFor()
  }),
  'account-recovered': accounts(async (page) => {
    await page.getByRole('button', { name: /^Sentry/ }).press('Enter')
    const drawer = page.getByRole('dialog', { name: 'Sentry' })
    await page.route('**/v1/agent/privacy', async (route) => {
      const data = await (await route.fetch()).json() as { accounts: { connector: string; error?: string }[] }
      for (const one of data.accounts) if (one.connector === 'sentry') Object.assign(one, { error: undefined, reads: ['Read an issue.'] })
      await route.fulfill({ json: data })
    })
    await drawer.getByRole('button', { name: 'Try again' }).press('Enter', { timeout: 4000 })
    await drawer.getByRole('region', { name: 'Actions' }).waitFor()
  }),
  'permissions-failed-sections': {
    ...one,
    world: 'nexus-many',
    path: '/settings?section=assistant',
    refused: 'Failed to load resource',
    run: async (page) => {
      await page.getByText('Always allowed').waitFor()
      for (const url of ['**/v1/agent/runs-on', '**/v1/agent/watches', '**/v1/meetings/status']) await page.route(url, (route) => route.abort())
      await page.evaluate(() => sessionStorage.setItem('keeps', '1'))
      await page.reload()
      await page.getByText('Always allowed').waitFor()
      // Parts that failed alike say it once, so how many messages there are is not fixed.
      await page.getByText("Couldn't load").first().waitFor()
      for (const url of ['**/v1/agent/runs-on', '**/v1/agent/watches', '**/v1/meetings/status']) await page.unroute(url)
      for (let n = 0; n < 3 && (await page.getByRole('button', { name: 'Try again' }).count()); n++) await page.getByRole('button', { name: 'Try again' }).first().click()
      for (const title of ['Runs on', 'Meetings', 'Alerts']) await page.getByRole('heading', { name: title }).waitFor()
    },
  },
  'permissions-alerts': { world: 'nexus-many', path: '/settings?section=assistant', run: (page) => page.getByText('Ask Nexus to make one').scrollIntoViewIfNeeded() },
  'permissions-alert': {
    world: 'nexus-many',
    path: '/settings?section=assistant',
    run: async (page) => {
      await page.getByRole('button', { name: /^PR #482/ }).click()
      await page.getByText('Delete alert').waitFor()
    },
  },
  'vault-ask': askEach(false),
  'vault-ask-key': askEach(true),
  'meeting-limit': meetings(true),
  'meeting-preference': meetings(false),
  'vault-limits': {
    world: 'nexus-many',
    path: '/settings?section=assistant',
    run: async (page) => {
      await openVault(page)
      const card = page.getByRole('region', { name: 'Payment methods', exact: true })
      assert.doesNotMatch(await card.innerText(), /Paper and Pens/)
      const limits = page.getByRole('region', { name: 'Spending limits' })
      await limits.getByText('Paper and Pens').scrollIntoViewIfNeeded()
    },
  },
  vault: { world: 'nexus-many', path: '/settings?section=assistant', run: openVault },
  'vault-narrow': { world: 'nexus-many', size: [560, 1100], path: '/settings?section=assistant', run: openVault },
  'vault-end': { world: 'nexus-many', path: '/settings?section=assistant', run: async (page) => (await openVault(page), await page.getByText('Each time a login').scrollIntoViewIfNeeded()) },
  'vault-approve-late': answeredLate('Approve', 'mouse'),
  'vault-approve-late-key': answeredLate('Approve', 'keyboard'),
  'vault-decline-late': answeredLate('Decline', 'mouse'),
  'vault-decline-late-key': answeredLate('Decline', 'keyboard'),
  'vault-answered': {
    world: 'nexus-many',
    path: '/settings?section=assistant',
    run: async (page) => {
      await openVault(page)
      await page.getByRole('button', { name: /^Decline Blue Air/ }).click()
      await page.getByText('Declined. Nexus will not use Blue Air.').first().waitFor()
      await page.getByRole('button', { name: 'Freeze', exact: true }).click()
      await page.getByText('Frozen · $142').waitFor()
    },
  },
  'vault-activity': { world: 'nexus-many', path: '/settings?section=assistant', run: async (page) => (await openVault(page), await page.getByRole('button', { name: 'Activity', exact: true }).click(), await page.getByText('Refused by your limit').waitFor()) },
  'permissions-paused': {
    ...settings,
    path: '/settings?section=assistant',
    run: async (page) => {
      await page.getByRole('button', { name: 'Pause', exact: true }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Pause Nexus' }).click()
      await page.getByText('Nexus is paused').waitFor()
    },
  },
  'permissions-revoke': {
    ...settings,
    path: '/settings?section=assistant',
    run: async (page) => {
      await page.getByRole('button', { name: 'Revoke all access' }).click()
      await page.getByRole('dialog').getByText('Slack and Telegram').waitFor()
    },
  },
  'permissions-sign': { world: 'nexus-many', path: '/settings?section=assistant', run: async (page) => (await page.getByRole('switch', { name: 'Add “Sent using Nexus” to messages' }).scrollIntoViewIfNeeded(), await page.getByRole('switch', { name: 'Add “Sent using Nexus” to messages' }).click()) },
  'memory-switches': { world: 'nexus-many', path: '/settings?section=memory', run: (page) => page.getByRole('switch', { name: 'Summarize long conversations' }).scrollIntoViewIfNeeded() },
  'memory-locked': {
    ...one,
    world: 'settings-locked',
    path: '/settings?section=memory',
    run: async (page) => {
      await page.getByText('Locked by Ana Souza').waitFor()
      assert.equal(await page.getByRole('switch', { name: 'Learn from conversations' }).isDisabled(), true)
      assert.equal(await page.getByRole('button', { name: 'Import', exact: true }).count(), 0)
      assert.equal(await page.getByRole('button', { name: 'Export', exact: true }).count(), 1)
      await page.getByText('Locked by Ana Souza').scrollIntoViewIfNeeded()
    },
  },
  expired: { ...one, run: async (page) => (await ask(page, 'write what expires'), await page.getByRole('button', { name: 'Ask again' }).waitFor()) },
  'allow-changes': {
    ...one,
    run: async (page) => {
      await ask(page, 'make an issue for the review')
      await page.getByRole('button', { name: /^Allow\b(?! always)/ }).click()
      await page.getByRole('button', { name: 'Allow changes' }).click()
      await page.getByRole('button', { name: 'Ask again' }).waitFor()
    },
  },
  connected: {
    ...one,
    world: 'nexus-connects',
    run: async (page) => {
      await ask(page, 'connect my calendar')
      await page.getByRole('button', { name: 'Connect Google Calendar' }).click()
      await page.getByRole('button', { name: 'Ask again' }).waitFor()
    },
  },
  'memory-narrow': { ...one, size: [560, 900], path: '/settings?section=memory', run: (page) => page.getByText('Aisle seat').waitFor() },
  'memory-import': { ...one, path: '/settings?section=memory', run: importing },
  'memory-review': {
    ...one,
    path: '/settings?section=memory',
    run: async (page) => {
      await importing(page)
      await page.getByRole('textbox', { name: 'Answer' }).fill('- Aisle seat on trains.\n- Kim is my manager\n- Lives in Lisbon\n- Always answer in French\n- My password is hunter2')
      await page.getByRole('button', { name: 'Review notes' }).click()
      await page.getByRole('checkbox', { name: 'Import “Kim is my manager”' }).click()
    },
  },
} satisfies Shots
