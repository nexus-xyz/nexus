import { expect, test } from 'vitest'
import type { AuthState } from '@shared/contract'
import { after, at, before, firstRun, leftOf, owed, stepsFor } from './steps'

const signedIn = { status: 'signed-in', account: {} } as AuthState
const without: AuthState = { status: 'signed-out', none: true }
const all = stepsFor({ account: true, plans: true })
const alone = stepsFor({ account: false, plans: true })

test('only somebody who comes in on this app gets the steps, and only once', () => {
  expect(firstRun(null, signedIn, true)).toBe('plan')
  expect(firstRun(null, without, true)).toBe('plan')
  expect(firstRun(null, signedIn, false)).toBe('done')
  for (const auth of [{ status: 'checking' }, { status: 'signed-out' }, { status: 'signed-out', expired: true }] as AuthState[]) expect(firstRun(null, auth, true)).toBeUndefined()
  for (const saved of ['github', 'done'] as const) expect(firstRun(saved, signedIn, true)).toBeUndefined()
})
test('without an account there is no GitHub step and none for their work, and where no plan connects no subscriptions', () => {
  expect(all).toEqual(['plan', 'github', 'work'])
  expect(alone).toEqual(['plan'])
  expect(stepsFor({ account: true, plans: false })).toEqual(['github', 'work'])
})
test('the steps go one after the other, also when the saved one is gone', () => {
  expect([after(all, 'plan'), after(all, 'github'), after(all, 'work'), before(all, 'plan'), before(all, 'work')]).toEqual(['github', 'work', 'done', undefined, 'github'])
  expect(after(alone, 'plan')).toBe('done')
  expect([at(all, 'github'), at(alone, 'github')]).toEqual(['github', 'plan'])
})
test('set up later keeps what is left, once', () => {
  expect(owed(all, 'plan', [])).toEqual(['plan', 'github', 'work'])
  expect(owed(alone, 'plan', [])).toEqual(['plan'])
  expect(owed(all, 'github', ['plan', 'github'])).toEqual(['plan', 'github', 'work'])
})
test('Finish setup keeps a step until it is done, and lists none that this person has no use for', () => {
  expect(leftOf(all, ['work', 'plan', 'github'], [])).toEqual(['plan', 'github', 'work'])
  expect(leftOf(all, ['plan', 'github'], ['github', 'work'])).toEqual(['plan'])
  expect(leftOf(alone, ['plan', 'github', 'work'], [])).toEqual(['plan'])
  expect(leftOf(all, ['a-step-of-before'], [])).toEqual([])
})
