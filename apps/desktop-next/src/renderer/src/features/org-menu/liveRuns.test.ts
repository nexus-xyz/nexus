import { expect, test } from 'vitest'
import { runningIn } from './liveRuns'

const me = { id: 'p', name: 'Me', personal: true }
const acme = { id: 't1', slug: 'acme', name: 'Acme', personal: false, role: 'admin' }

test('"2 running" beside another organization where agents work, by its slug or its id, and never beside this one', () => {
  const beta = { id: 't2', name: 'Beta', personal: false }
  const runs = { acme: 2, t2: 1, p: 3 }
  expect([me, acme, beta].map((org) => runningIn(org, runs, 'p'))).toEqual([undefined, '2 running', '1 running'])
  expect(runningIn(acme, {}, 'p')).toBeUndefined()
  expect(runningIn(acme, undefined, 'p')).toBeUndefined()
})
