import { describe, expect, it } from 'vitest'
import { canConnect, categoriesOf, disconnectAsk, groupOf, inOrder, isFound, levelsFor, ownerOf, shelfOf, splitRequests, statusOf, tabOf } from './connectorWords'
import type { Availability, Connection, Connector, ConnectorRequest } from '@shared/rest/connections'

const connector = (over: Partial<Connector> = {}): Connector => ({ id: 'linear', name: 'Linear', purpose: '', category: '', oauth: true, offered: true, usable: 'yes', connects: ['user'], fields: [], about: '', ...over })
const account: Connection = { connector: 'linear', account: 'a', label: 'sam', scope: 'user', status: 'active' }

describe('where a connector sits', () => {
  it('refused or unchecked access wins over a saved account', () => {
    expect(shelfOf(connector(), [account], true)).toBe('connected')
    expect(shelfOf(connector({ usable: 'no' }), [account], true)).toBe('unavailable')
    expect(shelfOf(connector({ usable: 'unknown' }), [account], true)).toBe('unavailable')
  })
  it('splits what one can connect, what the organization set up, and what one may not', () => {
    expect(shelfOf(connector(), [], true)).toBe('discover')
    // Only the organization connected it: not "Connected" for the person.
    expect(shelfOf(connector(), [], true, true)).toBe('byOrg')
    expect(shelfOf(connector(), [account], true, true)).toBe('connected')
    expect(shelfOf(connector({ connects: ['org'] }), [], true)).toBe('byOrg')
    expect(shelfOf(connector(), [], false)).toBe('unavailable')
    expect(shelfOf(connector({ offered: false }), [], true)).toBeNull()
    expect(shelfOf(connector({ offered: false }), [account], true)).toBe('preview')
    expect(shelfOf(connector({ offered: false }), [], true, true)).toBe('preview')
  })
  it('says one thing about each row', () => {
    expect(statusOf(connector(), [{ ...account, status: 'needs_reconnect' }])?.text).toBe('Reconnect needed')
    expect(statusOf(connector(), [account, account])?.text).toBe('2 accounts')
    // One shelf for what a person cannot use: the row says why, before anything about an account.
    expect(statusOf(connector({ usable: 'no' }), [account])?.text).toBe('Turned off')
    expect(statusOf(connector({ usable: 'unknown' }), [account])?.text).toBe("Couldn't check access")
    expect(statusOf(connector(), [], false)?.text).toBe('Personal accounts off')
  })
})

describe('a way to connect', () => {
  const key = { name: 'token', label: 'Token', description: '', example: '', secret: true, required: true }
  it('is a sign-in or a key, and a connector can have neither', () => {
    expect(canConnect(connector())).toBe(true)
    expect(canConnect(connector({ oauth: false, fields: [key] }))).toBe(true)
    expect(canConnect(connector({ oauth: false }))).toBe(false)
  })
})

describe('whose account it is', () => {
  // Both have the name of the company: only the owner tells them apart.
  const mine: Connection = { ...account, label: 'Acme' }
  const shared: Connection = { ...mine, scope: 'org' }
  it('says it beside the name', () => {
    expect(ownerOf(mine, 'Acme')).toBe('Only you, in Acme')
    expect(ownerOf(shared, 'Acme')).toBe('Shared by Acme')
    expect(ownerOf(mine, 'Sam', true)).toBe('Only you')
  })
  it('asks another question for one that others use', () => {
    expect(disconnectAsk('Linear', mine, 'Acme')).toEqual({ title: 'Disconnect your Linear account?', body: 'This removes Acme for you only.' })
    expect(disconnectAsk('Linear', mine, 'Acme', { shares: true }).body).toBe('This removes Acme for you only. The account that Acme shares stays connected.')
    expect(disconnectAsk('Linear', shared, 'Acme')).toEqual({ title: "Disconnect Acme's Linear account?", body: 'This removes Acme for everyone in Acme who uses it, not only for you.' })
  })
})

describe('finding a connector', () => {
  it('searches what it does, and never who has an account', () => {
    const jira = connector({ name: 'Jira', category: 'Work', about: 'issue_create Create an issue' })
    expect(isFound(jira, 'create issue')).toBe(true)
    expect(isFound(jira, account.label)).toBe(false)
    expect(isFound(jira, 'jira', 'work')).toBe(true)
    expect(isFound(jira, 'jira', 'Files')).toBe(false)
  })
  it('counts two spellings of a category as one', () => {
    expect(categoriesOf([connector({ category: 'Files' }), connector({ category: 'files' }), connector({ category: 'Code' }), connector()])).toEqual(['Code', 'Files'])
  })
  it('puts each place behind one filter', () => {
    const rule = (over: Partial<Availability>): Availability => ({ name: 'a', availability: 'available', teams: [], byDefault: false, offered: true, ...over })
    expect([rule({}), rule({ availability: 'disabled' }), rule({ availability: 'disabled', offered: false })].map(groupOf)).toEqual(['on', 'off', 'preview'])
    expect((['connected', 'byOrg', 'unavailable', 'preview', 'off'] as const).map(tabOf)).toEqual(['connected', 'connected', 'discover', 'preview', 'off'])
  })
  it('offers only the access that can be saved, and shows the one set now', () => {
    const offers = (availability: string, choices?: string[]) => levelsFor({ availability, choices }).map((level) => `${level.value}${'disabled' in level && level.disabled ? ' (no)' : ''}`)
    expect(offers('disabled')).toEqual(['disabled', 'available', 'enabled_for_all'])
    expect(offers('disabled', ['disabled', 'enabled_for_all'])).toEqual(['disabled', 'enabled_for_all'])
    expect(offers('available', ['disabled', 'enabled_for_all'])).toEqual(['disabled', 'available (no)', 'enabled_for_all'])
  })
  it('has the ones to reconnect first', () => {
    const one = (name: string, status: Connection['status']) => ({ name, accounts: [{ ...account, status }] })
    expect(inOrder([one('b', 'active'), one('A', 'active'), one('z', 'needs_reconnect')]).map((o) => o.name)).toEqual(['z', 'A', 'b'])
  })
})

describe('splitting requests', () => {
  const request = (id: string, state: ConnectorRequest['state']): ConnectorRequest => ({
    id, connector: 'stripe', team: null, requestedBy: 'u_1', requestedAt: '2026-12-10T09:00:00Z', note: '', state, decidedBy: '', decidedAt: '',
  })
  it('puts open requests apart from decided ones, in their order', () => {
    const all = [request('a', 'approved'), request('b', 'held'), request('c', 'declined'), request('d', 'held')]
    const { open, decided } = splitRequests(all)
    expect(open.map((one) => one.id)).toEqual(['b', 'd'])
    expect(decided.map((one) => one.id)).toEqual(['a', 'c'])
  })
})
