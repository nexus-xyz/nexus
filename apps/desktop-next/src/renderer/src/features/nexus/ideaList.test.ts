import { expect, it } from 'vitest'
import type { Connection, Connector } from '@shared/rest/connections'
import { ideasFor, readsLine, toConnect } from './ideaList'

const one = (id: string, more: Partial<Connector> = {}): Connector => ({ id, name: id, purpose: `About ${id}`, category: '', oauth: true, offered: true, usable: 'yes', connects: ['user'], fields: [], about: '', ...more })
const account = (connector: string, scope: string): Connection => ({ connector, account: 'a', label: 'a', scope, status: 'active' })

it('offers only accounts that the person can connect and has not', () => {
  const all = [one('gmail'), one('slack'), one('own'), one('off', { offered: false }), one('no', { usable: 'no' }), one('unknown', { usable: 'unknown' }), one('org', { connects: ['org'] })]
  expect(toConnect(all, [account('gmail', 'user'), account('slack', 'org')])).toEqual([{ id: 'slack', name: 'slack', gives: 'Read your channels and threads' }, { id: 'own', name: 'own', gives: 'About own' }])
  expect(toConnect(Array.from({ length: 9 }, (_, n) => one(`c${n}`)), [])).toHaveLength(6)
})

it('suggests only what the connectors here can answer', () => {
  const asks = (catalog?: Connector[]) => ideasFor(catalog).map(([, line]) => line)
  const calendar = 'What is on my calendar tomorrow?'
  expect(asks([one('google-calendar')])).toContain(calendar)
  for (const more of [{ offered: false }, { usable: 'no' }, { usable: 'unknown' }] as const) expect(asks([one('google-calendar', more)])).not.toContain(calendar)
  expect(asks([one('linear'), one('google-calendar', { offered: false })])[1]).toBe('List my open Linear issues')
  // Those that need no connector stay, also when the catalog could not be read.
  expect(asks()).toEqual(['Draft a polite reply that moves our Thursday meeting to Friday', 'How much did I spend on AI last week?', 'What do you remember about me?'])
})

it('names an organization only where there is one', () => {
  expect(readsLine(['Gmail', 'GitHub'], 'Acme')).toBe('Acme’s Nexus can read Gmail and GitHub.')
  expect(readsLine(['Gmail'], '')).toBe('Nexus can read Gmail.')
  expect(readsLine([], 'Acme')).toBe(false)
})
