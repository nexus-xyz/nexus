import { expect, it, vi } from 'vitest'
import type { PlansView } from '@shared/contract'
import type { AgentAccess } from '@shared/rest/agents'
import { needsComputer, newPays, paysFor, planRow } from './pays'

vi.mock('@/services/platform', () => ({ platform: () => ({ has: { localEngine: true } }), call: async () => null, on: () => () => {} }))

const bot = { runsOn: 'cloud', owner: 'person', agent: 'claude-code', pays: 'plan' } as const
const codex = { ...bot, agent: 'codex', pays: undefined }
const access: AgentAccess = { plansAllowed: true, agents: [{ agent: 'codex', name: 'Codex', install: '', route: 'subscription', from: 'preference', routes: [] }] }
const cloud: PlansView = { approvals: [{ agent: 'codex', id: 'pln_1', kept: 'server' }], offers: { codex: 'on' }, approving: [] }

it('lets a personal Codex bot use the cloud account without an open desktop app', () => {
  const pays = paysFor({ ...codex, pays: 'plan' }, 'Acme', true, true)!
  expect(pays).toMatchObject({ payer: 'plan', plan: 'ChatGPT plan', locked: undefined })
  expect(planRow(pays, cloud, false, true)).toMatchObject({ off: false })
  expect(newPays(codex, 'Acme', cloud, access, false, true)).toEqual({ pays: 'plan', budget: 'Acme budget' })
  expect(needsComputer({ agent: 'codex', pays: 'plan' })).toBe(false)
  expect(needsComputer(bot)).toBe(true)
  expect(needsComputer({ ...bot, runsOn: 'local' })).toBe(false)
})

it('honors the cloud billing preference and explicit choices', () => {
  const gateway: AgentAccess = { ...access, agents: [{ ...access.agents[0]!, route: 'gateway' }] }
  expect(newPays(codex, '', cloud, gateway, true, true).missing).toBeTruthy()
  expect(newPays({ ...codex, pays: 'plan' }, '', cloud, gateway, true, true).pays).toBe('plan')
  gateway.agents[0]!.routes.push({ route: 'gateway', available: false, plan: '', reason: '', access: '', provider: 'openai' })
  expect(newPays(codex, '', cloud, gateway, true, true).pays).toBe('plan')
  expect(newPays({ ...codex, pays: 'credits' }, '', cloud, access, true, true)).toEqual({ pays: 'credits', budget: 'Team budget' })
})

it('blocks unsupported, non-personal and policy-disabled plans', () => {
  expect(paysFor({ ...bot, owner: 'company' }, 'Acme', true, true)).toMatchObject({ payer: 'budget', locked: "Company bots are billed to Acme's budget." })
  expect(paysFor({ ...bot, agent: 'pi' }, 'Acme', true, true)?.locked).toBeTruthy()
  expect(paysFor({ ...codex, pays: 'plan' }, 'Acme', false, true)).toMatchObject({ locked: "Acme doesn't allow personal plans." })
  expect(paysFor({ ...bot, owner: 'unknown' }, '', true, true)?.payer).toBe('budget')
  expect(paysFor({ ...bot, runsOn: 'byoc' }, 'Acme', true, true)).toBeUndefined()
  expect(newPays({ ...codex, pays: 'plan' }, '', cloud, { ...access, plansAllowed: false }, true, true).missing).toBeTruthy()
})

it('never substitutes a Claude login, an inactive ChatGPT account or interactive device login', () => {
  const views: PlansView[] = [
    { ...cloud, reading: true }, { ...cloud, unread: true }, { ...cloud, confirm: 'pending' }, { ...cloud, signInAgain: true },
    { ...cloud, offers: { codex: 'off' } }, { ...cloud, offers: { codex: 'own_cloud' } },
    { ...cloud, approvals: [{ ...cloud.approvals[0]!, idle: 'ended' }] },
    { ...cloud, bots: true, approvals: [{ agent: 'claude', id: 'c_1', kept: 'computer' }] },
    { ...cloud, offers: {}, approvals: [{ agent: 'codex', id: 'c_2', kept: 'nowhere' }] },
  ]
  for (const view of views) {
    expect(planRow(paysFor(codex, '', true, true)!, view, true, true)?.off).toBe(true)
    expect(newPays({ ...codex, pays: 'plan' }, '', view, access, true, true)).toMatchObject({ pays: undefined, missing: expect.any(String) })
  }
  expect(newPays(codex, '', cloud, undefined, true, true).missing).toBeTruthy()
})

it('keeps the existing Claude desktop rules separate from ChatGPT', () => {
  const pays = paysFor({ ...bot, pays: 'credits' }, 'Acme', true, true)!
  const desktop = { ...cloud, bots: true }
  expect(planRow(pays, desktop, true, true)?.off).toBe(false)
  expect(planRow(pays, cloud, true, true)).toEqual({ off: true, detail: 'Connect your Claude plan in Settings first.' })
  expect(planRow(pays, { ...cloud, offers: { claude: 'on' } }, true, true)?.off).toBe(true)
  expect(planRow(pays, cloud, false, true)).toBeUndefined()
  expect(planRow(paysFor(bot, '', true, true)!, cloud, false, true)?.off).toBe(true)
  expect(newPays({ ...bot, pays: undefined }, '', desktop, access, true, true).pays).toBe('plan')
  expect(newPays({ ...bot, pays: undefined }, '', desktop, undefined, true, true).missing).toBeTruthy()
  expect(newPays({ ...bot, owner: 'company', pays: undefined }, '', desktop, access, true, true).pays).toBe('credits')
})

it('requires server support even when the owner has a cloud login', () => {
  expect(paysFor(codex, '', true, false)?.locked).toMatch(/unavailable/)
  expect(newPays({ ...codex, pays: 'plan' }, '', cloud, access, true, false).missing).toBeTruthy()
})
