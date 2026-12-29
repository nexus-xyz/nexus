import { expect, test } from 'vitest'
import type { Connection, Connector } from '@shared/rest/connections'
import { joinedOf, SOURCES, standingOf } from './sources'

const connector = (id: string, more: Partial<Connector> = {}): Connector => ({ id, name: id, purpose: '', category: '', oauth: true, offered: true, usable: 'yes', connects: ['user'], fields: [], about: '', ...more })
const account = (id: string, more: Partial<Connection> = {}): Connection => ({ connector: id, account: 'a', label: 'sam@acme.example', scope: 'user', status: 'active', ...more })
const [slack, linear, google] = SOURCES as [(typeof SOURCES)[0], (typeof SOURCES)[0], (typeof SOURCES)[0]]
const all = ['gmail', 'google-calendar', 'google-drive'].map((id) => connector(id))
const member = { own: true, org: false }
const admin = { own: true, org: true }

test('Google is one row for what the person may use, and asks only for what is missing', () => {
  expect(standingOf(google, all, [], member)).toEqual({ line: 'Gmail, Calendar and Drive', connected: false, missing: ['gmail', 'google-calendar', 'google-drive'], scopes: ['user'] })
  expect(standingOf(google, all, [account('gmail')], member)).toMatchObject({ line: "Calendar and Drive aren't connected yet", connected: false, missing: ['google-calendar', 'google-drive'] })
  expect(standingOf(google, all, [account('gmail'), account('google-calendar'), account('google-drive', { status: 'needs_reconnect' })], member)).toMatchObject({ line: "Drive isn't connected yet", missing: ['google-drive'] })
  // The organization turned Gmail off: the other two are all there is.
  const without = [connector('gmail', { usable: 'no' }), ...all.slice(1)]
  expect(standingOf(google, without, [], member)).toMatchObject({ line: 'Calendar and Drive', missing: ['google-calendar', 'google-drive'] })
  expect(standingOf(google, without, [account('google-calendar'), account('google-drive')], member)).toMatchObject({ line: 'Connected as sam@acme.example', connected: true, missing: [] })
})
test("the person's own account comes before the organization's, which takes an admin", () => {
  const both = [connector('linear', { connects: ['user', 'org'] })]
  expect(standingOf(linear, both, [], admin)?.scopes).toEqual(['user', 'org'])
  expect(standingOf(linear, both, [], member)?.scopes).toEqual(['user'])
  const shared = [connector('slack', { connects: ['org'] })]
  expect(standingOf(slack, shared, [], admin)?.scopes).toEqual(['org'])
  expect(standingOf(slack, shared, [], member)).toMatchObject({ line: 'An owner or admin can connect it', missing: [] })
  expect(standingOf(slack, shared, [account('slack', { scope: 'org', label: 'Acme' })], member)).toMatchObject({ line: 'Connected to Acme', connected: true })
})
test('a place that is not offered here has no row', () => {
  expect(standingOf(slack, [], [], admin)).toBeUndefined()
  expect(standingOf(slack, [connector('slack', { offered: false })], [], admin)).toBeUndefined()
})
test('a place stands beside the mark with its first account that works', () => {
  expect(joinedOf([account('google-drive'), account('slack', { status: 'needs_reconnect' }), account('github')])).toEqual(['google'])
})
