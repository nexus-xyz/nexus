import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// What the organization shares outside it: the admins' list, one share of it, and the Share of a page.

const NARROW = { size: [390, 780] as [number, number] }
const list = (run: (page: Page) => Promise<unknown> = async () => {}, more: object = {}) => ({ world: 'external-shares', path: '/settings?section=external-shares', run: async (page: Page) => (await page.getByText('Launch numbers for investors').waitFor(), await run(page)), ...more })
const box = (page: Page, name: string) => page.getByRole('dialog', { name })
const menu = async (page: Page, name: string, item: string) => {
  await page.getByRole('button', { name: `Actions for ${name}` }).first().click()
  await page.getByRole('menuitem', { name: item }).click()
}
const share = async (page: Page) => {
  await menu(page, 'Spend dashboard', 'Share…')
  await box(page, 'Spend dashboard').getByText('Opened 31 times · Reported once').waitFor()
  await box(page, 'Spend dashboard').getByText(/External · Opened 4 times/).waitFor()
}
const yours = (run: (page: Page) => Promise<unknown>, more: object = {}) => ({ world: 'external-shares', path: '/library?tab=yours', run, ...more })
const reported = async (page: Page) => {
  await box(page, 'Launch numbers for investors').getByText('Opened 208 times · Reported 3 times').waitFor()
}
/** The Inbox's notice leads here. */
const FROM_INBOX = { world: 'external-shares', path: '/settings?section=external-shares&row=art_10' }

const add = (keys: boolean, choose = true) => yours(async (page) => {
  await share(page)
  const dialog = box(page, 'Spend dashboard')
  const field = dialog.getByLabel('Add people, teams or emails')
  const writes: string[] = []
  page.on('request', (request) => {
    if (request.method() === 'POST' && /\/(share|access)$/.test(request.url())) writes.push(request.url())
  })
  await field.fill('ana li')
  const suggestion = dialog.getByRole('button', { name: /Ana Lima/ })
  await suggestion.waitFor()
  await field.press('Enter')
  if (await field.inputValue() !== 'ana li' || writes.length || await dialog.getByRole('list', { name: 'People with access' }).getByText('Ana Lima').count()) throw new Error('A partial name must not add anyone')
  if (!(await dialog.getByText('Pick a name from the list.').count())) throw new Error('Explain how to choose the listed person')
  if (!choose) return
  if (keys) await suggestion.press('Enter')
  else await suggestion.click()
  await dialog.getByRole('list', { name: 'People with access' }).getByText('Ana Lima').waitFor()
  await dialog.locator('[aria-busy="false"]').first().waitFor()
  if (writes.length !== 1) throw new Error('Share only after the person is chosen')
  if (!(await field.evaluate((el) => el === document.activeElement))) throw new Error('Return to the field after choosing a person')
})

export default {
  'partial-name': add(false, false),
  'add-person': add(false),
  'add-keys': add(true),
  message: yours(async (page) => {
    const message = 'I prepare the weekly report for our planning meeting. I need the totals and the list of projects from last quarter.'
    await page.route('**/v1/artifacts/art_4/access', (route) => route.fulfill({ json: { people: [
      { email: 'kim@partner.example', status: 'granted', opens: 4 },
      { email: 'jo@partner.example', status: 'requested', message },
    ] } }))
    await share(page)
    const words = box(page, 'Spend dashboard').getByText(message)
    if (await words.evaluate((el) => el.scrollWidth > el.clientWidth)) throw new Error('Show the full request')
  }),
  list: list(),
  'list-narrow': list(undefined, NARROW),
  picked: list(async (page) => {
    await page.getByRole('button', { name: /^Select all/ }).click()
    await page.getByRole('button', { name: /^Stop sharing \d/ }).waitFor()
  }),
  ending: list(async (page) => {
    await page.getByRole('checkbox', { name: 'Select Launch numbers for investors' }).click()
    await page.getByRole('checkbox', { name: 'Select Press kit' }).click()
    await page.getByRole('button', { name: 'Stop sharing 2' }).click()
    await box(page, 'Stop sharing 2 links?').waitFor()
  }),
  ended: list(async (page) => {
    await page.getByRole('checkbox', { name: 'Select Launch numbers for investors' }).click()
    await page.getByRole('button', { name: 'Stop sharing 1' }).click()
    await box(page, 'Stop sharing 1 link?').getByRole('button', { name: 'Stop sharing' }).click()
    await page.getByText('Turned off 1 link.').first().waitFor()
    await page.getByText('Launch numbers for investors').waitFor({ state: 'detached' })
  }),
  none: list(async (page) => {
    await page.getByRole('textbox', { name: 'Search titles' }).or(page.getByRole('searchbox', { name: 'Search titles' })).fill('zebra')
    await page.getByText('Nothing matches these filters').waitFor()
  }),
  reported: { ...FROM_INBOX, run: reported },
  'reported-narrow': { ...FROM_INBOX, run: reported, ...NARROW },
  // Turned off from the list itself: its dialog says so and offers nothing more.
  one: list(async (page) => {
    await page.getByRole('button', { name: 'Press kit', exact: true }).click()
    await box(page, 'Press kit').getByText('kim@partner.example').waitFor()
    if ((await box(page, 'Press kit').getByText(/Opened 2 times/).count()) !== 1) throw new Error('Show the count once')
    // The last person goes only with the link.
    if (await box(page, 'Press kit').getByRole('button', { name: 'Remove kim@partner.example' }).count()) throw new Error('The last person can be removed')
  }),
  share: yours(share),
  'share-narrow': yours(share, NARROW),
  approved: yours(async (page) => {
    await share(page)
    await box(page, 'Spend dashboard').getByRole('button', { name: 'Approve jo@partner.example' }).click()
    await box(page, 'Spend dashboard').getByRole('list', { name: 'Requests' }).waitFor({ state: 'detached' })
    await box(page, 'Spend dashboard').getByRole('list', { name: 'People with access' }).getByText('jo@partner.example').waitFor()
  }),
  // One leaves, and the link of the other stays the same one.
  removed: yours(async (page) => {
    const asked: string[] = []
    page.on('request', (request) => request.method() !== 'GET' && asked.push(`${request.method()} ${new URL(request.url()).pathname.replace(/^.*\/v1/, '/v1')}`))
    await share(page)
    await box(page, 'Spend dashboard').getByRole('button', { name: 'Viewer: what lee@partner.example can do' }).click()
    await page.getByRole('menuitem', { name: 'Remove access' }).click()
    await box(page, 'Spend dashboard').getByText('lee@partner.example').waitFor({ state: 'detached' })
    const expiry = box(page, 'Spend dashboard').getByRole('combobox', { name: 'Link expires' })
    if (/\d+\/\d+\//.test(await expiry.innerText())) throw new Error('Name the month of the expiry date')
    const wrote = asked.filter((one) => /artifacts|pages/.test(one))
    if (wrote.join() !== 'POST /v1/artifacts/art_4/access') throw new Error(`It sent ${wrote.join()}`)
  }),
  // A member has neither the page nor a word of it.
  member: { world: 'member', path: '/settings?section=external-shares', run: async (page: Page) => { await page.getByRole('main').getByRole('heading').first().waitFor(); if (await page.getByText('External shares').count()) throw new Error('A member sees External shares') } },
} satisfies Shots
