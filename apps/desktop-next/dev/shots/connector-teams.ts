import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const path = '/settings?section=connector-rules'

// Open GitHub's drawer and pick Core and Platform with the keyboard only, then read the question.
const openAndPick = async (page: Page) => {
  await page.getByRole('button', { name: 'GitHub', exact: true }).focus()
  await page.keyboard.press('Enter')
  const drawer = page.getByRole('dialog', { name: 'GitHub' })
  const trigger = drawer.locator('button[aria-label^="Teams that can use GitHub"]:enabled')
  await trigger.waitFor()
  await trigger.focus()
  await page.keyboard.press('Enter')
  const list = page.getByRole('listbox', { name: 'Teams that can use GitHub' })
  await list.waitFor()
  await page.waitForFunction(() => document.activeElement?.getAttribute('role') === 'listbox')
  await page.keyboard.press('Enter')
  if ((await page.getByRole('option', { name: 'Core', exact: true }).getAttribute('aria-selected')) !== 'true') throw new Error('Core was not picked by the keyboard')
  await page.keyboard.press('ArrowDown')
  await page.keyboard.press('Enter')
  if ((await page.getByRole('option', { name: 'Platform', exact: true }).getAttribute('aria-selected')) !== 'true') throw new Error('Platform was not picked by the keyboard')
  await page.keyboard.press('Escape')
  await list.waitFor({ state: 'hidden' })
  const picked = drawer.getByRole('button', { name: 'Teams that can use GitHub: Core, Platform', exact: true })
  await picked.waitFor()
  await page.keyboard.press('Shift+Tab')
  await page.waitForFunction(() => document.activeElement?.getAttribute('aria-label') === 'Save the teams of GitHub')
  await page.keyboard.press('Enter')
  const ask = page.getByRole('dialog', { name: 'Change access to GitHub?' })
  await ask.waitFor()
  const said = (await ask.innerText()).replace(/\s+/g, ' ')
  const wanted = 'Now: Personal accounts only. After: Personal accounts only (teams: Core, Platform). Only these teams can use it. Each person connects their own account, and agents use only that.'
  if (!said.includes(wanted)) throw new Error(`The question says: ${said}`)
  return { drawer, picked, ask }
}

const openDrawer = async (page: Page) => {
  await page.getByRole('button', { name: 'GitHub', exact: true }).click()
  const drawer = page.getByRole('dialog', { name: 'GitHub' })
  await drawer.waitFor()
  return drawer
}

/** Load again after a route is set, before the page asks Nexus for the teams and rules. */
const reload = async (page: Page) => {
  await page.reload()
  await page.locator('html[data-ready]').waitFor()
}

const teamNodes = (teams: readonly { slug: string; name: string }[]) =>
  teams.map(({ slug, name }) => ({ slug, name, level: 'team', parent: '', createdAt: '2026-01-05T00:00:00Z', members: 1, pending: 0, headcount: 1, childCount: 0, myRole: 'member', isDefault: false, leads: [], children: [] }))

const manyTeams = (page: Page) => {
  const teams = [
    { slug: 'core', name: 'Core' },
    { slug: 'core-team', name: 'Core Team' },
    { slug: 'design', name: 'Design' },
    { slug: 'growth', name: 'Growth' },
    { slug: 'operations', name: 'Operations' },
    { slug: 'platform', name: 'Platform' },
    { slug: 'support', name: 'Support' },
  ]
  return page.route(
    (url) => url.pathname.endsWith('/v1/teams') && url.searchParams.get('tree') === '1',
    (route) => route.fulfill({ json: { teams: teamNodes(teams), tree: teamNodes(teams) } }),
  )
}

/** The saved rules still name the teams in `names` for GitHub. */
const savedTeams = (page: Page, names: readonly string[]) =>
  page.route(
    (url) => url.pathname.endsWith('/v1/policies/connectors'),
    async (route) => {
      if (route.request().method() !== 'GET') return route.fallback()
      const answer = await route.fetch()
      const body = (await answer.json()) as { connectors: { name: string; teams?: string[] }[] }
      body.connectors = body.connectors.map((one) => (one.name === 'github' ? { ...one, teams: [...names] } : one))
      await route.fulfill({ response: answer, json: body })
    },
  )

/** Every box fits the window, and no text box runs past its width. */
const measure = async (page: Page, where: string) => {
  const size = await page.evaluate(() => {
    const doc = document.documentElement
    const dialog = document.querySelector<HTMLElement>('[role="dialog"]')!
    const box = dialog.getBoundingClientRect()
    const scroller = dialog.querySelector<HTMLElement>('.scroll-y')
    const trigger = dialog.querySelector<HTMLElement>('button[aria-label^="Teams that can use GitHub:"]')!
    const tb = trigger.getBoundingClientRect()
    const list = document.querySelector<HTMLElement>('[role="listbox"]')!
    const lb = list.getBoundingClientRect()
    const pop = (list.closest('[data-radix-popper-content-wrapper]') ?? list).getBoundingClientRect()
    return {
      viewport: [window.innerWidth, window.innerHeight],
      pageOverflow: doc.scrollWidth - doc.clientWidth,
      dialog: [box.left, box.top, box.right, box.bottom].map(Math.round),
      dialogOverflow: scroller ? scroller.scrollWidth - scroller.clientWidth : 0,
      trigger: [tb.left, tb.top, tb.right, tb.bottom].map(Math.round),
      listOverflow: list.scrollWidth - list.clientWidth,
      list: [lb.left, lb.top, lb.right, lb.bottom].map(Math.round),
      popover: [pop.left, pop.top, pop.right, pop.bottom].map(Math.round),
    }
  })
  console.log(`layout ${where}: ${JSON.stringify(size)}`)
  const vw = size.viewport[0]!
  const vh = size.viewport[1]!
  const inside = (box: number[]) => box[0]! >= -1 && box[1]! >= -1 && box[2]! <= vw + 1 && box[3]! <= vh + 1
  if (size.pageOverflow > 0) throw new Error(`${where}: the page is ${size.pageOverflow}px wider than the window`)
  if (size.dialogOverflow > 0) throw new Error(`${where}: the drawer is ${size.dialogOverflow}px wider than its box`)
  if (size.listOverflow > 0) throw new Error(`${where}: the team list is ${size.listOverflow}px wider than its box`)
  if (!inside(size.dialog)) throw new Error(`${where}: the drawer is outside the window: ${JSON.stringify(size.dialog)}`)
  if (!inside(size.trigger)) throw new Error(`${where}: the team button is outside the window: ${JSON.stringify(size.trigger)}`)
  if (!inside(size.popover)) throw new Error(`${where}: the picker is outside the window: ${JSON.stringify(size.popover)}`)
}

const showPicker = async (page: Page) => {
  const { picked } = await openAndPick(page)
  await page.keyboard.press('Escape')
  await page.getByRole('dialog', { name: 'Change access to GitHub?' }).waitFor({ state: 'hidden' })
  await picked.focus()
  await page.keyboard.press('Enter')
  await page.getByRole('listbox', { name: 'Teams that can use GitHub' }).waitFor()
}

const shot = (size?: [number, number], keepQuestion = false) => ({
  path,
  ...(size && { size }),
  run: async (page: Page) => {
    if (keepQuestion) await openAndPick(page)
    else {
      await showPicker(page)
      await page.evaluate(() => document.fonts.ready)
      await measure(page, `${size?.[0] ?? 1280}×${size?.[1] ?? 800}`)
    }
  },
})

/** The saved teams are only Core, and it is taken away, so the question must say that every team gets access. */
const opensAll = async (page: Page) => {
  await savedTeams(page, ['core'])
  await reload(page)
  const drawer = await openDrawer(page)
  const trigger = drawer.getByRole('button', { name: 'Teams that can use GitHub: Core', exact: true })
  await trigger.waitFor()
  await trigger.click()
  await page.getByRole('option', { name: 'Core', exact: true }).click()
  await page.keyboard.press('Escape')
  await page.getByRole('listbox').waitFor({ state: 'hidden' })
  await drawer.getByRole('button', { name: 'Teams that can use GitHub: All teams', exact: true }).waitFor()
  let puts = 0
  page.on('request', (request) => {
    if (request.method() === 'PUT' && new URL(request.url()).pathname.endsWith('/v1/policies/connectors/github')) puts++
  })
  await page.getByRole('button', { name: 'Save the teams of GitHub' }).click()
  const ask = page.getByRole('dialog', { name: 'Change access to GitHub?' })
  await ask.waitFor()
  const said = (await ask.innerText()).replace(/\s+/g, ' ')
  const wanted = 'Now: Personal accounts only (teams: Core). After: Personal accounts only. This opens it to every team in Acme. Each person connects their own account, and agents use only that.'
  if (!said.includes(wanted)) throw new Error(`The question says: ${said}`)
  return { drawer, ask, puts: () => puts }
}

export default {
  wide: shot(),
  narrow: shot([860, 900]),
  phone: shot([390, 844]),
  question: shot([860, 900], true),
  // A space in the search types a space, and changes no team.
  'space-in-search': {
    path,
    run: async (page) => {
      await manyTeams(page)
      await reload(page)
      const drawer = await openDrawer(page)
      const trigger = drawer.getByRole('button', { name: 'Teams that can use GitHub: All teams', exact: true })
      await trigger.waitFor()
      await trigger.click()
      const search = page.getByRole('combobox', { name: 'Search teams' })
      await search.waitFor()
      await search.pressSequentially('core team')
      assert.equal(await search.inputValue(), 'core team')
      assert.equal(await trigger.getAttribute('aria-label'), 'Teams that can use GitHub: All teams')
      const option = page.getByRole('option', { name: /Core Team/ })
      await option.waitFor()
      assert.equal(await option.getAttribute('aria-selected'), 'false')
      assert.equal(await page.locator('[role="option"][aria-selected="true"]').count(), 0)
    },
  },
  // Taking the last team away opens the connector to every team, and the question says so.
  'opens-all': { path, run: async (page) => void (await opensAll(page)) },
  // Cancel sends nothing and leaves the saved teams as Core.
  'opens-all-cancel': {
    path,
    run: async (page) => {
      const { drawer, ask, puts } = await opensAll(page)
      await ask.getByRole('button', { name: 'Cancel' }).click()
      await ask.waitFor({ state: 'hidden' })
      await page.waitForTimeout(100)
      assert.equal(puts(), 0)
      await drawer.getByRole('button', { name: 'Close' }).click()
      await drawer.waitFor({ state: 'hidden' })
      const again = await openDrawer(page)
      await again.getByRole('button', { name: 'Teams that can use GitHub: Core', exact: true }).waitFor()
    },
  },
  // A saved team that is no longer in the organization stays until it is removed, and can be picked again.
  'deleted-team': {
    path,
    run: async (page) => {
      await savedTeams(page, ['core', 'gone-team'])
      await reload(page)
      const drawer = await openDrawer(page)
      const trigger = drawer.getByRole('button', { name: 'Teams that can use GitHub: Core, gone-team', exact: true })
      await trigger.waitFor()
      await trigger.click()
      const gone = page.getByRole('option', { name: /gone-team/ })
      await gone.waitFor()
      assert.equal(await gone.getAttribute('aria-selected'), 'true')
      await gone.getByText('No longer in the list', { exact: true }).waitFor()
      await gone.click()
      assert.equal(await gone.getAttribute('aria-selected'), 'false')
      await gone.getByText('No longer in the list', { exact: true }).waitFor()
      await gone.click()
      assert.equal(await gone.getAttribute('aria-selected'), 'true')
      await page.getByRole('option', { name: 'Platform', exact: true }).click()
      assert.equal(await gone.getAttribute('aria-selected'), 'true')
      await gone.getByText('No longer in the list', { exact: true }).waitFor()
      assert.equal(await drawer.getByRole('button', { name: /^Teams that can use GitHub:/ }).getAttribute('aria-label'), 'Teams that can use GitHub: Core, gone-team, Platform')
      // The server refuses a save that names a deleted team, so Save waits until it is taken out.
      const save = drawer.getByRole('button', { name: 'Save the teams of GitHub' })
      await drawer.getByText('No longer in the list: gone-team. Remove it to save.', { exact: true }).waitFor()
      assert.equal(await save.isDisabled(), true)
      await gone.click()
      assert.equal(await save.isDisabled(), false)
    },
  },
  // The teams list fails: the picker is disabled, the reason is shown, and no team can be saved.
  'teams-failed': {
    path,
    refused: 'status of',
    run: async (page) => {
      let down = true
      await page.route(
        (url) => url.pathname.endsWith('/v1/teams'),
        (route) => down ? route.fulfill({ status: 500, json: { error: { code: 'internal', message: 'The server is having trouble.' } } }) : route.continue(),
      )
      await reload(page)
      const drawer = await openDrawer(page)
      await drawer.getByText("Couldn't load the teams.", { exact: false }).waitFor()
      const trigger = drawer.getByRole('button', { name: /^Teams that can use GitHub:/ })
      await trigger.waitFor()
      assert.equal(await trigger.isDisabled(), true)
      assert.equal(await drawer.getByRole('button', { name: 'Save the teams of GitHub' }).count(), 0)
      let puts = 0
      page.on('request', (request) => {
        if (request.method() === 'PUT' && new URL(request.url()).pathname.endsWith('/v1/policies/connectors/github')) puts++
      })
      down = false
      await drawer.getByRole('button', { name: 'Try again', exact: true }).click({ timeout: 3000 })
      await drawer.locator('button[aria-label^="Teams that can use GitHub"]:enabled').waitFor()
      assert.equal(puts, 0)
    },
  },
  // The save sends team slugs, and the version that was read, as before.
  save: {
    path,
    run: async (page) => {
      const drawer = await openDrawer(page)
      const trigger = drawer.getByRole('button', { name: 'Teams that can use GitHub: All teams', exact: true })
      await trigger.waitFor()
      await trigger.click()
      await page.getByRole('option', { name: 'Core', exact: true }).click()
      await page.getByRole('option', { name: 'Platform', exact: true }).click()
      await page.keyboard.press('Escape')
      await page.getByRole('listbox').waitFor({ state: 'hidden' })
      await page.getByRole('button', { name: 'Save the teams of GitHub' }).click()
      const ask = page.getByRole('dialog', { name: 'Change access to GitHub?' })
      await ask.waitFor()
      const [put] = await Promise.all([
        page.waitForRequest((request) => request.method() === 'PUT' && new URL(request.url()).pathname.endsWith('/v1/policies/connectors/github')),
        ask.getByRole('button', { name: 'Change' }).click(),
      ])
      assert.deepEqual(put.postDataJSON(), { availability: 'available', teams: ['core', 'platform'] })
      assert.equal(put.headers()['if-match'], '"1"')
      await ask.waitFor({ state: 'hidden' })
      await page.getByText(/Only Core, Platform/).first().waitFor({ timeout: 3000 })
    },
  },
} satisfies Shots
