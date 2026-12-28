import { expect, test } from 'vitest'
import type { AuthState } from '@shared/contract'
import { after, at, before, firstRun, owed, stepsFor } from './steps'

const signedIn = { status: 'signed-in', account: {} } as AuthState
const without: AuthState = { status: 'signed-out', none: true }
const all = stepsFor({ account: true, computer: true })
const alone = stepsFor({ account: false, computer: true })

test('only somebody who comes in on this app gets the steps, and only once', () => {
  expect(firstRun(null, signedIn, true)).toBe('plan')
  expect(firstRun(null, without, true)).toBe('plan')
  expect(firstRun(null, signedIn, false)).toBe('done')
  for (const auth of [{ status: 'checking' }, { status: 'signed-out' }, { status: 'signed-out', expired: true }] as AuthState[]) expect(firstRun(null, auth, true)).toBeUndefined()
  for (const saved of ['project', 'done'] as const) expect(firstRun(saved, signedIn, true)).toBeUndefined()
})
test('without an account there is no GitHub step, and in a browser no subscriptions', () => {
  expect(all).toEqual(['plan', 'github', 'project'])
  expect(alone).toEqual(['plan', 'project'])
  expect(stepsFor({ account: true, computer: false })).toEqual(['github', 'project'])
})
test('the steps go one after the other, also when the saved one is gone', () => {
  expect([after(all, 'plan'), after(all, 'project'), before(all, 'plan'), before(all, 'project')]).toEqual(['github', 'done', undefined, 'github'])
  expect([after(alone, 'plan'), before(alone, 'project')]).toEqual(['project', 'plan'])
  expect([at(all, 'github'), at(alone, 'github')]).toEqual(['github', 'project'])
})
test('set up later keeps what is left, once', () => {
  expect(owed(all, 'plan', [])).toEqual(['plan', 'github', 'project'])
  expect(owed(alone, 'plan', [])).toEqual(['plan', 'project'])
  expect(owed(all, 'project', ['plan', 'project'])).toEqual(['plan', 'project'])
})
