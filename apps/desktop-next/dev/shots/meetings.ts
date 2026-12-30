import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Meetings: the calendar, the notes, one meeting, and what each recurring one does. And what each press leads to.

const NARROW = { size: [390, 844] as [number, number] }
const TALL = { size: [1280, 2100] as [number, number] }
const at = (path: string, run: (page: Page) => Promise<unknown>, more: object = {}) => ({ world: 'meetings', path, run, ...more })
const button = (page: Page, name: string) => page.getByRole('main').getByRole('button', { name, exact: true })
const calendar = (page: Page) => page.getByText('Call with a new customer').waitFor()
const list = (page: Page) => page.getByText('Board preparation').waitFor()
const notes = async (page: Page) => (await page.getByText('The Free plan stays as it is.').waitFor(), await page.getByRole('checkbox').first().waitFor())
const dialog = (page: Page, name: string) => page.getByRole('dialog').getByRole('button', { name, exact: true }).click()
const more = async (page: Page, item: string) => (await button(page, 'More for this meeting').click(), await page.getByRole('menuitem', { name: item }).click())
const gone = async (page: Page, name: string) => assert.equal(await button(page, name).count(), 0, `"${name}" is there`)
const PRICING = '/meeting/mtg_pricing'

export default {
  calendar: at('/meetings', calendar),
  'calendar-phone': at('/meetings', calendar, NARROW),
  // A recurring event asks which ones. Then it stands in the list, and as a recurring meeting.
  'add-which': at('/meetings', async (page) => (await button(page, 'Add Nexus').nth(1).click(), await page.getByRole('menuitem', { name: 'Every event' }).waitFor())),
  added: at('/meetings', async (page) => {
    await button(page, 'Add Nexus').first().click()
    await page.getByText('Nexus joins a minute before the start').waitFor()
    assert.equal(await button(page, 'Add Nexus').count(), 1, 'it can be added twice')
  }),
  removed: at('/meetings', async (page) => {
    await button(page, 'Remove').click()
    await dialog(page, 'Remove')
    await page.getByRole('dialog').waitFor({ state: 'detached' })
    await page.getByText('Missed').waitFor()
  }),
  connect: at('/meetings', (page) => button(page, 'Connect').waitFor(), { world: 'meetings-connect' }),
  'connect-opens': at('/meetings', async (page) => (await button(page, 'Connect').click(), await page.getByText('Google Calendar').first().waitFor()), { world: 'meetings-connect' }),
  admin: at('/meetings', (page) => page.getByText("Google Calendar isn't available").waitFor(), { world: 'meetings-admin' }),
  'calendar-failed': at('/meetings', (page) => button(page, 'Try again').waitFor(), { world: 'meetings-failed', refused: '502' }),
  'no-bot': at('/meetings', async (page) => (await page.getByText("can't join calls on this server").waitFor(), await calendar(page), await gone(page, 'Add Nexus')), { world: 'meetings-no-bot' }),
  'calendar-none': at('/meetings', (page) => page.getByText('No meetings in the next 7 days').waitFor(), { world: 'meetings-none' }),
  off: at('/meetings', (page) => page.getByText("Meetings aren't available").waitFor(), { world: 'meetings-off', refused: '404' }),
  notes: at('/meetings?tab=notes', list),
  'notes-phone': at('/meetings?tab=notes', list, NARROW),
  'notes-none': at('/meetings?tab=notes', (page) => page.getByText('No notes yet').waitFor(), { world: 'meetings-none' }),
  recurring: at('/meetings?tab=recurring', (page) => page.getByText('dana@northwind.example').waitFor()),
  'recurring-phone': at('/meetings?tab=recurring', (page) => page.getByText('dana@northwind.example').waitFor(), NARROW),
  // A name is no channel's id. It is not sent, and it stays.
  'recurring-wrong': at('/meetings?tab=recurring', async (page) => {
    const channel = page.getByRole('textbox', { name: 'Slack channel' }).first()
    await channel.fill('#general')
    await page.getByText("A channel's ID, such as").waitFor()
    assert.ok(await button(page, 'Save').isDisabled(), 'a wrong channel can be saved')
  }),
  'recurring-changed': at('/meetings?tab=recurring', async (page) => {
    await button(page, 'Remove dana@northwind.example').click()
    await page.getByText('dana@northwind.example').waitFor({ state: 'detached' })
    await page.getByRole('switch', { name: 'Join every time' }).last().click()
    await page.getByText('Saved').first().waitFor()
  }),
  meeting: at(PRICING, notes, TALL),
  'meeting-phone': at(PRICING, notes, { size: [390, 2800] }),
  now: at('/meeting/mtg_now', (page) => button(page, 'Pause').waitFor()),
  paused: at('/meeting/mtg_now', async (page) => (await button(page, 'Pause').click(), await button(page, 'Resume').waitFor())),
  'now-removed': at('/meeting/mtg_now', async (page) => (await more(page, 'Remove Nexus'), await dialog(page, 'Remove'), await page.getByText('Nexus was removed from the call').waitFor())),
  failed: at('/meeting/mtg_retro', (page) => button(page, 'Try again').waitFor()),
  'failed-again': at('/meeting/mtg_retro', async (page) => (await button(page, 'Try again').click(), await page.getByText('Writing notes').waitFor())),
  missed: at('/meeting/mtg_board', (page) => page.getByText('Nobody let Nexus in').waitFor()),
  gone: at('/meeting/mtg_nothing', (page) => page.getByText('Meeting not found').waitFor(), { refused: '404' }),
  deleted: at(PRICING, async (page) => {
    await notes(page)
    await more(page, 'Delete')
    await dialog(page, 'Delete')
    await list(page)
    assert.equal(await page.getByText('Pricing with Northwind').count(), 0, 'the deleted meeting is still listed')
  }),
  // Invited, not the one who added Nexus: their own item is theirs, and the rest is only read.
  member: at('/meeting/mtg_weekly', async (page) => {
    await page.getByText('Check the search numbers again').waitFor()
    assert.equal(await button(page, 'Start').count(), 1, 'somebody else’s item can be started')
    for (const name of ['More for this meeting', 'Create link', 'Rename']) await gone(page, name)
  }, { world: 'meetings-member' }),
  'item-edit': at(PRICING, async (page) => {
    await button(page, 'Edit').click()
    await page.getByRole('textbox', { name: 'Action item' }).fill('Send Dana the prices by Wednesday')
    await button(page, 'Save').click()
    await page.getByText('Send Dana the prices by Wednesday').waitFor()
    await page.getByRole('textbox', { name: 'Action item' }).waitFor({ state: 'detached' })
  }),
  'item-ask': at(PRICING, async (page) => (await button(page, 'Start').click(), await page.getByRole('dialog').getByText('before it sends or starts anything').waitFor())),
  // Nexus gets it as a session of its own.
  'item-started': at(PRICING, async (page) => {
    await button(page, 'Start').click()
    await dialog(page, 'Start')
    await page.getByText('A follow-up from the meeting "Pricing with Northwind"').first().waitFor()
    assert.match(page.url(), /session/)
  }),
  link: at(PRICING, async (page) => {
    await button(page, 'Create link').click()
    await page.getByText('/m/made-up-link-of-a-meeting-000001').waitFor()
    await button(page, 'Copy').waitFor()
  }),
  'link-off': at(PRICING, async (page) => {
    await button(page, 'Create link').click()
    await button(page, 'Turn off').click()
    await dialog(page, 'Turn off')
    await button(page, 'Create link').waitFor()
    await gone(page, 'Turn off')
  }),
  emails: at(PRICING, async (page) => {
    await page.getByRole('checkbox', { name: /dana@/ }).click()
    await button(page, 'Email 2 people').click()
    await page.getByText('The notes will be sent').waitFor()
    await gone(page, 'Email 2 people')
    assert.equal(await page.getByText('Will be sent', { exact: true }).count(), 2)
  }),
  speaker: at(PRICING, async (page) => {
    await button(page, 'Rename').last().click()
    await page.getByRole('textbox', { name: 'Name of Speaker p3' }).fill('Dana Cole')
    await button(page, 'Save').click()
    await page.getByRole('listitem').getByText('Dana Cole').waitFor()
  }),
  // More words than one answer holds: the rest comes on a press, after the first.
  long: at(PRICING, async (page) => {
    await page.getByText('Sentence 500 of').waitFor()
    await button(page, 'Show more').click()
    await page.getByText('Sentence 620 of').waitFor()
    await gone(page, 'Show more')
  }, { world: 'meetings-long' }),
  nexus: at('/nexus', async (page) => (await button(page, 'Meetings').waitFor(), await page.getByText('Kim still waits').waitFor())),
  settings: at('/settings?section=assistant&row=meetings', async (page) => page.getByRole('button', { name: 'Calendar and notes' }).waitFor()),
} satisfies Shots
