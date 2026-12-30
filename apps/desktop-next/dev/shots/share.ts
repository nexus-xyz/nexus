import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Session menu › Share…, for a session of the cloud with no project. Every press is against the fake, which has
// Gateway's own rules.

const box = (page: Page) => page.getByRole('dialog', { name: 'Share session' })
const press = (page: Page, name: string | RegExp) => box(page).getByRole('button', { name, exact: typeof name === 'string' }).click()
const pick = (page: Page, name: string | RegExp) => box(page).getByRole('radio', { name }).click()
const open = async (page: Page) => {
  await page.getByRole('main').getByRole('button', { name: 'Share', exact: true }).click()
  await box(page).waitFor()
}
const gone = async (page: Page, words: string | RegExp) => {
  if (await box(page).getByText(words).count()) throw new Error(`It says ${String(words)}`)
}
const at = (session: string, run: (page: Page) => Promise<unknown>, more: object = {}) => ({ world: 'share', path: `/session/${session}`, run: async (page: Page) => (await open(page), await run(page)), ...more })
const NARROW = { size: [390, 780] as [number, number] }

const form = async (page: Page) => {
  await box(page).getByRole('radiogroup').waitFor()
  // Nobody is chosen for the person, and nothing is sent until they press Share.
  if (await box(page).getByRole('radio', { checked: true }).count()) throw new Error('Somebody is chosen already')
  if (await box(page).getByRole('button', { name: 'Share', exact: true }).isEnabled()) throw new Error('Share works with nobody chosen')
}
const link = async (page: Page) => {
  await box(page).getByText('Anyone with the link can open it').waitFor()
  await box(page).getByText(/Opened 14 times · Reported once/).waitFor()
  await box(page).getByText('An earlier version is shared too.').waitFor()
  await box(page).getByText('2 newer messages are private.').waitFor()
}

const searchTeams = (keys: boolean, send = true) => ({
  path: '/session/ch_trip',
  world: 'share',
  run: async (page: Page) => {
    const teams = Array.from({ length: 8 }, (_, i) => ({ name: 'Team ' + i, slug: 'team-' + i }))
    await page.route('**/v1/teams', (route) => route.fulfill({ json: { teams } }))
    await open(page)
    const dialog = box(page)
    const teamsRow = dialog.getByRole('radio', { name: /^Teams/ })
    const first = dialog.getByRole('checkbox', { name: 'Team 0' })
    if (keys) {
      await teamsRow.press('Space')
      await first.press('Space')
    } else {
      await teamsRow.click()
      await first.click()
    }
    const search = dialog.getByRole('textbox', { name: 'Search teams' })
    await search.fill('Team 1')
    const share = dialog.getByRole('button', { name: 'Share', exact: true })
    if (!(await share.isEnabled())) throw new Error('No team selected')
    await share.evaluate((button) => button.addEventListener('click', () => button.setAttribute('data-pressed', '')))
    await search.press('Enter')
    if (await dialog.locator('[data-pressed]').count()) throw new Error('Search must keep the team selection open')
    await search.fill('')
    if (!(await first.isChecked())) throw new Error('The chosen team changed')
    if (!send) return
    if (keys) await share.press('Enter')
    else await share.click()
    await dialog.getByText('Team 0 can open it').waitFor()
  },
})

const removeReader = (keys: boolean) => at('ch_mail', async (page) => {
  const dialog = box(page)
  const activate = (name: string) => keys ? dialog.getByRole('button', { name, exact: true }).press('Enter') : press(page, name)
  const remove = 'Remove kim@partner.example'
  await activate(remove)
  const question = dialog.getByRole('group', { name: remove })
  if (!(await question.isVisible())) throw new Error('Confirm which reader to remove')
  await activate('Cancel')
  if (!(await dialog.getByRole('button', { name: remove }).evaluate((el) => el === document.activeElement))) throw new Error('Cancel should return focus to Remove')
  await activate(remove)
  if (!keys) return
  await question.getByRole('button', { name: 'Remove', exact: true }).press('Enter')
  await dialog.getByText('kim@partner.example', { exact: true }).waitFor({ state: 'detached' })
})

const domain = (keys: boolean, correct = false) => at('ch_trip', async (page) => {
  const dialog = box(page)
  const outside = dialog.getByRole('radio', { name: /^People outside Acme/ })
  if (keys) await outside.press('Space')
  else await outside.click()
  const addresses = dialog.getByRole('textbox', { name: 'Email addresses' })
  await addresses.fill('kim@other.example')
  if (keys) await addresses.press('Tab')
  else await dialog.getByRole('heading').first().click()
  const share = dialog.getByRole('button', { name: 'Share', exact: true })
  if (await share.isEnabled()) throw new Error('Check the domain before offering Share')
  await dialog.getByText('Your organization does not allow sharing with kim@other.example.').waitFor()
  await gone(page, /will be able to open it/)
  if (!correct) return
  await addresses.fill('kim@eu.partner.example')
  if (keys) await share.press('Enter')
  else await share.click()
  await dialog.getByText('kim@eu.partner.example can open it').waitFor()
}, { world: 'share-rules' })

// The rules can change after the form opens.
const changedRules = (keys: boolean) => at('ch_trip', async (page) => {
  const dialog = box(page)
  const outside = dialog.getByRole('radio', { name: /^People outside Acme/ })
  if (keys) await outside.press('Space')
  else await outside.click()
  await page.route('**/v1/chat/sessions/ch_trip/share', (route) => route.fulfill({ status: 403, json: { error: { code: 'external_domain_not_allowed', message: 'Your organization does not allow sharing with kim@partner.example.' } } }))
  await dialog.getByRole('textbox', { name: 'Email addresses' }).fill('kim@partner.example')
  if (keys) await dialog.getByRole('button', { name: 'Share', exact: true }).press('Enter')
  else await press(page, 'Share')
  await dialog.getByRole('alert').getByText(/Couldn't share the session\. Your organization does not allow sharing with kim@partner\.example/).waitFor()
  await gone(page, /kim@partner\.example (can|will be able to) open it/)
}, { world: 'share-rules', refused: '403' })

export default {
  domain: domain(false),
  'domain-keys': domain(true),
  'correct-domain': domain(false, true),
  'correct-domain-keys': domain(true, true),
  'remove-reader': removeReader(false),
  'remove-keys': removeReader(true),
  search: searchTeams(false, false),
  'search-share': searchTeams(false),
  'search-keys': searchTeams(true),
  audience: at('ch_trip', async (page) => {
    const dialog = box(page)
    const org = dialog.getByRole('radio', { name: /^Anyone at Acme/ })
    await org.press('ArrowDown')
    const teams = dialog.getByRole('radio', { name: /^Teams/ })
    if (!(await teams.isChecked()) || !(await teams.evaluate((el) => el === document.activeElement))) throw new Error('ArrowDown should select and focus Teams')
    await teams.press('ArrowUp')
    await org.press('ArrowUp')
    if (!(await dialog.getByRole('radio', { name: /^People outside/ }).isChecked())) throw new Error('Arrows should skip unavailable choices')
  }, { world: 'share-rules' }),
  form: at('ch_trip', form),
  'form-narrow': at('ch_trip', form, NARROW),
  // Chosen, shared, copied, and stopped again.
  org: at('ch_trip', async (page) => {
    await pick(page, /^Anyone at Acme/)
    await box(page).getByText('Anyone at Acme will be able to open it.').waitFor()
    await press(page, 'Share')
    await box(page).getByText('Anyone at Acme can open it').waitFor()
    await gone(page, /newer message/)
  }),
  stopped: at('ch_link', async (page) => {
    await link(page)
    await press(page, 'Stop sharing')
    await box(page).getByText('The link stops working.').waitFor()
    await press(page, 'Stop sharing')
    await form(page)
    await press(page, 'Versions')
    await box(page).getByText(/^Turned off/).nth(1).waitFor()
  }),
  teams: at('ch_trip', async (page) => {
    await pick(page, /^Teams/)
    await box(page).getByText('Choose at least one team.').waitFor()
    await box(page).getByRole('checkbox', { name: 'Core' }).click()
    await box(page).getByText('Core will be able to open it.').waitFor()
  }),
  people: at('ch_trip', async (page) => {
    await pick(page, /^People at Acme/)
    await box(page).getByRole('checkbox', { name: 'Ana Lima' }).click()
    await press(page, 'Share')
    await box(page).getByText('Ana Lima can open it').waitFor()
  }),
  public: at('ch_trip', async (page) => {
    await pick(page, /^Anyone with the link/)
    await box(page).getByRole('combobox', { name: 'Link expires' }).waitFor()
  }),
  link: at('ch_link', link),
  'link-narrow': at('ch_link', link, NARROW),
  // The newer messages go out, to the same people. What was shared before stays.
  latest: at('ch_link', async (page) => {
    await press(page, 'Share latest')
    await box(page).getByText(/^Version 3/).first().waitFor()
    await gone(page, /newer message/)
    await box(page).getByText('2 earlier versions are shared too.').waitFor()
    await press(page, 'Versions')
    await press(page, 'Turn off version 1')
    await box(page).getByRole('button', { name: 'Turn off', exact: true }).click()
    await box(page).getByText(/^Turned off/).waitFor()
  }),
  mail: at('ch_mail', async (page) => {
    await box(page).getByText('“Kim sent me here.”').waitFor()
  }),
  'mail-answered': at('ch_mail', async (page) => {
    await press(page, 'Approve jo@partner.example')
    await press(page, 'Remove jo@partner.example')
    await press(page, 'Remove')
    await box(page).getByText('jo@partner.example').waitFor({ state: 'detached' })
  }),
  change: at('ch_mail', async (page) => {
    await press(page, 'Change access')
    const emails = box(page).getByRole('textbox', { name: 'Email addresses' })
    await emails.fill('kim@partner.example, nope')
    await gone(page, /Not an email address/)
    if (await box(page).getByRole('button', { name: 'Share', exact: true }).isEnabled()) throw new Error('Complete the address first')
    await emails.blur()
    await box(page).getByText('Not an email address: nope').waitFor()
    const chosen = box(page).getByRole('radio', { checked: true })
    if ((await chosen.locator('svg').count()) !== 2) throw new Error('Mark the chosen audience')
  }),
  // What the organization does not allow stays in sight, with the reason.
  rules: at('ch_trip', async (page) => {
    await box(page).getByText('Your organization has turned off public links. You can share with specific people.').waitFor()
    const off = box(page).getByRole('radio', { name: /^Anyone with the link/ })
    if (await off.isEnabled()) throw new Error('A public link can be chosen')
    if ((await off.evaluate((one) => getComputedStyle(one).opacity)) !== '1') throw new Error('The reason a choice is off is dimmed')
    await pick(page, /^People outside Acme/)
    await box(page).getByText('Allowed domains: partner.example').waitFor()
    if (await box(page).getByRole('switch', { name: 'Readers can continue in a copy' }).isEnabled()) throw new Error('Readers outside can continue')
  }, { world: 'share-rules' }),
  refused: changedRules(false),
  'refused-keys': changedRules(true),
  // Nobody can say who can open it: no form to press in, and no "only you".
  down: at('ch_trip', async () => {}, {
    refused: '500',
    run: async (page: Page) => {
      await page.route(/\/v1\/chat\/sessions\/ch_trip$/, (route) => route.fulfill({ status: 500, contentType: 'application/json', body: JSON.stringify({ error: { code: 'unavailable', message: 'Try again in a minute.' } }) }))
      await open(page)
      await box(page).getByRole('alert').waitFor()
    },
  }),
  // A coding session has no Share, here or in the cloud.
  none: {
    world: 'share',
    path: '/session/cs_talk',
    run: async (page) => {
      await page.getByRole('button', { name: 'Session options' }).click()
      await page.getByRole('menuitem', { name: 'Rename' }).waitFor()
      if (await page.getByRole('menuitem', { name: /^Share/ }).count()) throw new Error('A coding session has Share')
      if (await page.getByRole('main').getByRole('button', { name: 'Share', exact: true }).count()) throw new Error('A coding session has a Share button')
    },
  },
} satisfies Shots
