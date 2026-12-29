import { expect, test } from 'vitest'
import { listedOrgs, orgMeta, pinnedTarget, runningIn } from './orgs'

const me = { id: 'p', name: 'Me', personal: true }
const acme = { id: 't1', slug: 'acme', name: 'Acme', personal: false, role: 'admin' }

test('the second line of an account', () => {
  expect([me, acme].map(orgMeta)).toEqual(['Just you', 'acme · admin'])
})

test('a pinned organization with switching off is the only one, and a sign-in moves to it', () => {
  const policy = { pinned: 'acme', switching: false }
  expect(listedOrgs([me, acme], policy)).toEqual([acme])
  expect(listedOrgs([me, acme], { switching: true })).toEqual([me, acme])
  expect(pinnedTarget([me, acme], policy, 'p')).toBe('t1')
  expect(pinnedTarget([me, acme], policy, 't1')).toBeUndefined()
  expect(pinnedTarget([me, acme], { switching: true }, 'p')).toBeUndefined()
})

test('"2 running" beside another organization where agents work, by its slug or its id, and never beside this one', () => {
  const beta = { id: 't2', name: 'Beta', personal: false }
  const runs = { acme: 2, t2: 1, p: 3 }
  expect([me, acme, beta].map((org) => runningIn(org, runs, 'p'))).toEqual([undefined, '2 running', '1 running'])
  expect(runningIn(acme, {}, 'p')).toBeUndefined()
  expect(runningIn(acme, undefined, 'p')).toBeUndefined()
})
