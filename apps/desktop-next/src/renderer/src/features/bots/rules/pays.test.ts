import { expect, it } from 'vitest'
import { firstPays, nobodyPays, paysFor, planRow } from './pays'

const bot = { runsOn: 'cloud', owner: 'person', agent: 'claude-code', pays: 'plan' } as const

it('lets a plan pay only for the person’s own Claude bot, where the organization allows it', () => {
  expect(paysFor(bot, 'Acme', true)).toEqual({ payer: 'plan', plan: 'Claude plan', budget: 'Acme budget', locked: undefined })
  expect(paysFor({ ...bot, owner: 'company' }, 'Acme', true)).toMatchObject({ payer: 'budget', locked: "Company bots are billed to Acme's budget." })
  expect(paysFor({ ...bot, agent: 'codex' }, 'Acme', true)).toMatchObject({ payer: 'budget', locked: "A bot can't run on a ChatGPT plan yet." })
  expect(paysFor({ ...bot, agent: 'pi' }, 'Acme', true)).toMatchObject({ locked: 'Only Claude Code bots can run on a plan.' })
  expect(paysFor(bot, 'Acme', false)).toMatchObject({ payer: 'budget', locked: "Acme doesn't allow personal plans." })
})
it('an owner that this app cannot read never pays from a plan', () => expect(paysFor({ ...bot, owner: 'unknown' }, '', true)?.payer).toBe('budget'))
it('says nothing of a bot on a computer of the company', () => expect(paysFor({ ...bot, runsOn: 'byoc' }, 'Acme', true)).toBeUndefined())

it('offers a plan only where this app can start runs on it, and says why not', () => {
  const pays = paysFor({ ...bot, pays: 'credits' }, 'Acme', true)!
  const web = { starts: false, desktop: false, taken: false }
  expect(planRow(pays, { ...web, starts: true, desktop: true })).toMatchObject({ off: false })
  expect(planRow(pays, { ...web, desktop: true })).toEqual({ off: true, detail: 'Connect your Claude plan in Settings first.' })
  expect(planRow(pays, { ...web, desktop: true, taken: true })).toEqual({ off: true, detail: "Bots can't run on a plan right now." })
  expect(planRow(pays, web)).toBeUndefined()
  // Chosen in the desktop app: the website says so.
  expect(planRow(paysFor(bot, 'Acme', true)!, web)).toMatchObject({ off: true })
  expect(planRow(paysFor({ ...bot, owner: 'company' }, 'Acme', true)!, web)).toMatchObject({ off: true, detail: "Company bots are billed to Acme's budget." })
})

it('a new bot is on the plan where this app can start its runs, and else nobody pays until the person says who', () => {
  expect(firstPays({ starts: true, plansAllowed: true })).toBe('plan')
  // The website, no plan connected, or a server that takes none for bots.
  expect(firstPays({ starts: false, plansAllowed: true })).toBeUndefined()
  // Not read yet.
  expect(firstPays({ starts: true, plansAllowed: undefined })).toBeUndefined()
  const pays = paysFor({ ...bot, pays: undefined }, 'Acme', true)!
  expect(nobodyPays(pays, { starts: false, desktop: true, taken: false })).toBe('Nobody pays for this bot yet. Connect your Claude plan in Settings first.')
  expect(nobodyPays(pays, { starts: false, desktop: false, taken: false })).toBe('Nobody pays for this bot yet. Your Claude plan can pay for it in the desktop app.')
})
it('a company bot stays on the budget, whatever a personal one starts with', () => expect(paysFor({ ...bot, owner: 'company', pays: 'plan' }, 'Acme', true)?.payer).toBe('budget'))
