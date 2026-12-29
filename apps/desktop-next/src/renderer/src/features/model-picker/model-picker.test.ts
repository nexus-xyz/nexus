import { expect, it } from 'vitest'
import type { AgentAccount, AgentStatus } from '@shared/nexus-kit/protocol/types'
import type { AgentAccess } from '@shared/rest/agents'
import { type Account, accountsOf, agentsOn, keyOf, offersOf, staysOn, tagsOf } from './accounts'
import { leftOf, loginsOf, modelSpent, nearLimit, nextAccounts } from './goesOn'
import { after, modeDoes, nameOf, walked } from './modes'
import { samePin } from './pins'
import { accountRows, foundRows, isPinned, type Models, olderOf, pinRows, shownRows } from './rows'

const NOW = Date.parse('2026-12-24T10:00:00Z')
const choice = (value: string, name = value) => ({ value, name })
const account = (id: string, email: string, more: Partial<AgentAccount> = {}): AgentAccount => ({ id, state: 'signedIn', email, ...more })
const agent = (id: string, plan: string, accounts: AgentAccount[], more: Partial<AgentStatus> = {}) => ({ agent: id, name: id, plan, install: { state: 'installed' }, checkedAt: '2026-12-24T09:59:00Z', accounts, can: ['signIn'], ...more }) as AgentStatus
const access = (plansAllowed = true) => ({ plansAllowed, agents: ['claude', 'codex'].map((agent) => ({ agent, name: agent, route: 'gateway', routes: [{ route: 'gateway', available: true }, { route: 'subscription', available: true, plan: agent === 'claude' ? 'Claude' : 'ChatGPT' }] })) }) as unknown as AgentAccess
const statuses = [
  agent('codex', 'ChatGPT', [account('', 'ana@acme.com', { starts: true })]),
  agent('claude', 'Claude', [account('', 'ana@acme.com'), account('a_2', 'ana@personal.dev', { starts: true })]),
]
const from = { runs: ['opencode', 'codex', 'claude'].map((agent) => ({ agent, providers: [] })), statuses, access: access(), budget: 'Acme budget', org: 'Acme', signedIn: true, here: true }
const accounts = accountsOf(from)
const keys = (all: readonly { key: string }[]) => all.map(({ key }) => key)
const byKey = (key: string): Account => accounts.find((one) => one.key === key)!

it('puts Nexus first, then Claude, then ChatGPT, whatever the server lists first', () => {
  expect(keys(accounts)).toEqual(['nexus', 'claude:', 'claude:a_2', 'codex:'])
  expect(accounts[0]).toMatchObject({ name: 'Nexus', about: 'Acme budget' })
})

it('shows only accounts that work in the place', () => {
  expect(keys(accountsOf({ ...from, here: false }))).toEqual(['nexus'])
  expect(offersOf({ ...from, here: false }, accounts)).toEqual([])
  // Where the server says that a plan can pay, it is there, with no name that nobody told.
  const cloud = accountsOf({ ...from, here: false, runs: [{ agent: 'codex', providers: ['nexus', 'subscription:codex:own'] }] })
  expect(cloud.at(-1)).toMatchObject({ key: 'codex:', name: 'ChatGPT plan', limits: [] })
  expect(cloud.at(-1)!.id).toBeUndefined()
})

it('in the cloud: the logins that the server keeps, and an offer for a plan that has none', () => {
  const cloud = { ...from, here: false, cloud: { offered: ['claude', 'codex'], logins: [{ id: 'pln_1', agent: 'claude', email: 'ana@acme.com', kept: 'server' as const }] } }
  const there = accountsOf(cloud)
  expect(there.map(({ key, name, id }) => [key, name, id])).toEqual([['nexus', 'Nexus', undefined], ['claude:pln_1', 'ana@acme.com', 'pln_1']])
  expect(offersOf(cloud, there)).toMatchObject([{ agent: 'codex', account: '' }])
  // It stays while its approval runs.
  expect(offersOf(cloud, there, ['claude']).map(({ agent }) => agent)).toEqual(['claude', 'codex'])
  expect(offersOf({ ...cloud, cloud: { offered: [], logins: [] } }, [])).toEqual([])
})

it('runs no agent through Nexus without a provider key, also where the server lists Nexus for it', () => {
  const gateway = (agent: string, available: boolean) => ({ agent, name: agent, route: 'subscription', routes: [{ route: 'gateway', available }] })
  const rules = { plansAllowed: true, agents: [gateway('claude', false), gateway('codex', true)] } as unknown as typeof from.access
  const cloud = { ...from, here: false, access: rules, runs: ['claude', 'codex'].map((agent) => ({ agent, providers: ['nexus'] })) }
  expect(agentsOn(cloud, accountsOf(cloud)[0]!)).toEqual(['codex'])
})

it('never invents an account when the engine lists none', () => {
  const old = accountsOf({ ...from, statuses: undefined })
  expect(old.map(({ name }) => name)).toEqual(['Nexus', 'Claude plan', 'ChatGPT plan'])
  expect(accountsOf({ ...from, statuses: [agent('claude', 'Claude', [{ id: '', state: 'signedOut' }])], runs: [{ agent: 'claude', providers: [] }] }).length).toBe(1)
})

it('uses one account for each email: the one that new sessions start on', () => {
  const twice = agent('claude', 'Claude', [account('', 'ana@acme.com'), account('a_2', 'Ana@acme.com', { starts: true })])
  expect(keys(accountsOf({ ...from, statuses: [twice], runs: [{ agent: 'claude', providers: [] }] }))).toEqual(['nexus', 'claude:a_2'])
})

it('tells two accounts of one provider apart by what differs', () => {
  expect(tagsOf(['ana@acme.com'])).toEqual([undefined])
  expect(tagsOf(['ana@acme.com', 'ana@personal.dev'])).toEqual(['AC', 'PE'])
  expect(tagsOf(['ana@acme.com', 'bo@acme.com'])).toEqual(['AN', 'BO'])
  expect(tagsOf(['dev.one@acme.com', 'dev.two@acme.com'])).toEqual(['ON', 'TW'])
  expect(tagsOf(['', ''])).toEqual(['1', '2'])
  expect(accounts.map(({ tag }) => tag)).toEqual([undefined, 'AC', 'PE', undefined])
})

it('locks the plans of an organization that allows none, and offers none to connect', () => {
  const off = { ...from, access: access(false) }
  expect(accountsOf(off).map(({ why }) => why)).toEqual([undefined, ...Array(3).fill('Personal plans are off for Acme.')])
  expect(offersOf({ ...off, statuses: [] }, [])).toEqual([])
})

it('offers the plans that are not connected', () => {
  const none = { ...from, statuses: [agent('claude', 'Claude', [{ id: '', state: 'signedOut' }]), agent('codex', 'ChatGPT', [], { install: { state: 'missing' } as AgentStatus['install'] })] }
  expect(offersOf(none, accountsOf(none))).toMatchObject([{ agent: 'claude', signsIn: true }, { agent: 'codex', signsIn: false }])
})

it('knows which account pays now', () => {
  expect(keyOf(accounts, 'claude', 'nexus')).toBe('nexus')
  expect(keyOf(accounts, 'claude', 'subscription:claude:own')).toBe('claude:a_2')
  expect(keyOf(accounts, 'claude', 'subscription:claude:own', '')).toBe('claude:')
  // Its account was signed out since: no other one gets the mark.
  expect(keyOf(accounts, 'claude', 'subscription:claude:own', 'a_9')).toBe('claude:a_9')
})

it('says what is used by the limit that ends first', () => {
  const at = (hours: number) => new Date(NOW + hours * 3_600_000).toISOString()
  const limits = [{ label: 'Session', usedPercent: 20, resetsAt: at(2) }, { label: 'Weekly', usedPercent: 91, resetsAt: at(50) }]
  expect(leftOf(limits, NOW)).toMatchObject({ low: true, text: expect.stringMatching(/^91% used this week, resets /) as string })
  expect(leftOf([{ ...limits[0]!, usedPercent: 100 }], NOW)).toMatchObject({ spent: true, text: expect.stringMatching(/^Used up until /) as string })
  expect(leftOf([{ ...limits[0]!, usedPercent: 100, resetsAt: at(-1) }], NOW)?.spent).toBeUndefined()
  expect(leftOf([], NOW)).toBeUndefined()
  const opus = [{ label: 'Opus', models: ['opus'], usedPercent: 100 }]
  expect(leftOf(opus, NOW)).toBeUndefined()
  expect([modelSpent(opus, { id: 'x', name: 'Opus 5.6' }, NOW), modelSpent(opus, { id: 'y', name: 'Haiku' }, NOW)]).toEqual(['Used up', undefined])
})

it('moves an open Claude session to another account, and says why others stay', () => {
  const to = (key: string, runs: string, session: { agent: string; current: string }, moves = true) => staysOn({ ...session, moves }, byKey(key), runs, (one) => one, () => 'other agent')
  expect(to('claude:a_2', 'claude', { agent: 'claude', current: 'claude:' })).toBeUndefined()
  expect(to('codex:', 'codex', { agent: 'codex', current: 'codex:a_3' }, false)).toContain('keeps one account')
  // An older engine does not say that Claude can.
  expect(to('claude:a_2', 'claude', { agent: 'claude', current: 'claude:' }, false)).toContain('keeps one account')
  expect(to('nexus', 'claude', { agent: 'claude', current: 'claude:' })).toContain('Start a new one to use your organization\'s key')
  expect(to('claude:', 'claude', { agent: 'claude', current: 'nexus' })).toContain('this plan')
  expect(to('codex:', 'codex', { agent: 'claude', current: 'claude:' })).toBe('other agent')
})

it('offers a used-up session the plans that have something left, and never an API key or what the agent cannot do', () => {
  const at = new Date(NOW + 3_600_000).toISOString()
  const used = (usedPercent: number, models?: string[]) => ({ limits: [{ label: 'Weekly', usedPercent, resetsAt: at, ...(models && { models }) }] })
  const all = [
    account('', 'ana@acme.com', used(100)),
    account('a_2', 'ana@personal.dev', used(80)),
    account('a_3', 'ana@third.dev', used(10)),
    account('a_4', 'ana@spent.dev', used(100)),
    account('a_5', 'ana@opus.dev', used(100, ['opus'])),
    account('a_6', 'ANA@acme.com', used(1)),
    account('a_7', 'key@acme.com', { state: 'apiKey' }),
    account('a_8', 'out@acme.com', { state: 'signedOut' }),
  ]
  const status = agent('claude', 'Claude', all, { can: ['moveSession'] })
  const ids = (one = status, current = '') => nextAccounts(one, current, 'claude-opus-5-6', NOW).map(({ id }) => id)
  expect(ids()).toEqual(['a_3', 'a_2'])
  expect(nextAccounts(status, '', 'claude-opus-5-6', NOW)[0]).toMatchObject({ name: 'ana@third.dev', left: expect.stringContaining('10% used this week') as string })
  // The same email twice is one account, and that one is used up.
  expect(ids(status, 'a_3')).toEqual(['a_2'])
  expect(ids(agent('claude', 'Claude', all))).toEqual([])
  expect(nextAccounts(undefined, '', undefined, NOW)).toEqual([])
})

const claude = [choice('opus', 'Opus 5.6'), choice('sonnet', 'Sonnet 5.6')]
const offers: Models[] = [
  { account: byKey('nexus'), agent: 'claude', models: claude },
  { account: byKey('nexus'), agent: 'codex', models: [choice('gpt', 'GPT-5.4')] },
  { account: byKey('claude:'), agent: 'claude', models: claude },
  { account: byKey('claude:a_2'), agent: 'claude', models: claude },
  { account: byKey('codex:'), agent: 'codex', models: undefined },
]
const find = (words: string, current = 'claude:') => foundRows(offers, words, (one) => (one === 'claude' ? 'Claude Code' : 'Codex'), current)

it('gives the first nine rows of an account their digits', () => {
  const many = Array.from({ length: 11 }, (_, at) => choice(`m${at}`))
  expect(accountRows([{ ...offers[0]!, models: many }], 'nexus').map(({ digit }) => digit)).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, undefined, undefined])
  expect(keys(accountRows(offers, 'nexus'))).toEqual(['nexus/claude/opus', 'nexus/claude/sonnet', 'nexus/codex/gpt'])
})

it('searches every account by every word, with the one that pays now first', () => {
  expect(keys(find('opus'))).toEqual(['claude:/claude/opus', 'nexus/claude/opus', 'claude:a_2/claude/opus'])
  expect(keys(find('opus', 'nexus'))[0]).toBe('nexus/claude/opus')
  expect(keys(find('personal sonnet'))).toEqual(['claude:a_2/claude/sonnet'])
  expect(keys(find('codex 5.4'))).toEqual(['nexus/codex/gpt'])
  expect(find('zzz')).toEqual([])
})

it('keeps pins in their order, each on its account, and says when one is gone', () => {
  const pins = [{ id: 'codex/gpt', name: 'GPT', account: 'nexus' }, { id: 'claude/opus', name: 'Opus', account: 'claude:a_2' }, { id: 'claude/old', name: 'Old', account: 'claude:' }, { id: 'claude/opus', name: 'Opus', account: 'claude:gone' }]
  const rows = pinRows(offers, pins, accounts)
  expect(rows.map(({ digit, account, why }) => [digit, account.key, why])).toEqual([[1, 'nexus', undefined], [2, 'claude:a_2', undefined], [3, 'claude:', 'Not available right now'], [4, 'claude:gone', "This account isn't connected here."]])
  expect([isPinned(pins, rows[1]!), isPinned(pins, accountRows(offers, 'claude:')[0]!)]).toEqual([true, false])
  // A pin from before accounts is the model on any of them.
  expect(samePin({ id: 'claude/opus', name: '' }, pins[1]!)).toBe(true)
})

it('folds the older models of a long list, and never the one in use', () => {
  const names = ['Opus 5.6', 'Sonnet 5.6', 'Haiku 5.5', 'Opus 5.10', 'Sonnet 5.1', 'Haiku 4.5', 'Fable']
  const rows = accountRows([{ ...offers[0]!, models: names.map((name) => choice(name)) }], 'nexus')
  const older = olderOf(rows, 'nexus/claude/Haiku 4.5')
  expect([...older]).toEqual(['nexus/claude/Opus 5.6', 'nexus/claude/Sonnet 5.1'])
  expect(shownRows(rows, older, false).map(({ digit }) => digit)).toEqual([1, 2, 3, 4, 5])
  expect(shownRows(rows, older, true)).toHaveLength(7)
  expect(olderOf(rows.slice(0, 6), undefined).size).toBe(0)
})

it('never walks into the mode that never asks', () => {
  const modes = ['default', 'plan', 'bypassPermissions'].map((value) => choice(value))
  expect(walked(modes)).toEqual(['default', 'plan'])
  expect(after(walked(modes), 'plan')).toBe('default')
  expect(after(walked(modes), 'bypassPermissions')).toBe('default')
  expect(modeDoes('codex', 'auto')).toContain('are checked')
  expect(modeDoes('claude', 'auto')).toContain('Risky actions are blocked')
  // Nexus's own agent has no such check, and does not say it has.
  expect(modeDoes('nexus', 'auto')).toBe("Doesn't ask. No safety checks.")
  // Codex has no mode that asks for commands alone.
  expect(modeDoes('codex', 'acceptEdits')).toContain('Ask first')
  expect(nameOf({ value: 'auto', name: 'Auto' } as never)).toBe('Auto-approve')
  // One name for a mode, whatever the agent calls it. Settings of the agent's own keep theirs.
  expect(['Bypass permissions', 'Full access', 'Agent managed'].map((name) => nameOf({ value: 'bypassPermissions', name } as never))).toEqual(['Do everything', 'Do everything', 'Agent managed'])
})

it('shows an open cloud session its own login, and others only when it can change', () => {
  const one = (id: string, rest = {}) => ({ id, agent: 'claude', kept: 'server' as const, ...rest })
  const mine = [one('pln_1'), one('pln_2'), one('pln_3', { idle: 'ended' }), one('pln_4', { agent: 'codex' }), one('c_5', { kept: 'computer' })]
  const ids = (id: string, canChange: boolean) => loginsOf(mine, 'claude', { id, canChange }).map((login) => login.id)
  expect(ids('pln_2', true)).toEqual(['pln_1', 'pln_2'])
  expect(ids('pln_2', false)).toEqual(['pln_2'])
  // Its own shows also when it ended, or is gone.
  expect(ids('pln_3', false)).toEqual(['pln_3'])
  expect(loginsOf(mine, 'claude', { id: 'pln_9', canChange: false })).toMatchObject([{ id: 'pln_9', plan: 'No longer connected' }])
})

it('says that a picked account is left near a limit, only where that can happen', () => {
  const own = { id: '', state: 'signedIn', starts: true } as AgentAccount
  const other = { id: 'a_2', state: 'signedIn' } as AgentAccount
  const status = (accounts: AgentAccount[], more: object = {}) => ({ agent: 'claude', switchesAccounts: true, can: ['moveSession'], accounts, ...more }) as AgentStatus
  expect(nearLimit(status([own, other]), 'a_2', true)).toBe('Near a limit, this session moves to another account')
  expect(nearLimit(status([own, other]), '')).toMatch(/^Near a limit, sessions move/)
  expect(nearLimit(status([own, other], { switchesAccounts: false }), '')).toBeUndefined()
  // Nowhere to go: the only other one is left out, or signed out. The one that new sessions start on takes them all the same.
  expect(nearLimit(status([own, { ...other, skipped: true }]), '')).toBeUndefined()
  expect(nearLimit(status([own, { ...other, state: 'signedOut' }]), '')).toBeUndefined()
  expect(nearLimit(status([{ ...own, skipped: true }, other]), 'a_2')).toBeDefined()
  // An engine that keeps a session on the account that its start named.
  expect(nearLimit(status([own, other]), 'a_2', false, { stays: true })).toBeUndefined()
  expect(nearLimit(status([own, other]), '', false, { stays: true, usual: true })).toMatch(/^Near a limit, sessions move/)
  expect(nearLimit(status([own, other]), 'a_2', true, { stays: true })).toMatch(/^Near a limit, this session moves/)
  expect(nearLimit(status([own, other]), '', true, { stays: true, usual: true })).toBeUndefined()
  // Open sessions of this agent never move.
  expect(nearLimit(status([own, other], { can: [] }), '', true)).toBeUndefined()
  expect(nearLimit(status([own, other], { can: [] }), '')).toMatch(/new sessions start/)
})
