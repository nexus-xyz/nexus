import { expect, test } from 'vitest'
import { planFirst } from './schedule'

const answer = (from: string, value = 'nexus', providers = ['nexus', 'subscription:claude:own']) => ({ start: { agent: { value: 'claude', from: 'default' }, provider: { value, from } }, choices: { provider: providers.map((value) => ({ value, name: value })) } }) as never
const agents = (state: string) => [{ agent: 'claude', name: 'Claude Code', install: {}, accounts: [{ id: '', state }] }] as never

test("the person's plan pays first, and never against a choice or where it can't", () => {
  expect(planFirst(answer('default'), agents('signedIn'))).toEqual({ agent: 'claude', provider: 'subscription:claude:own' })
  expect(planFirst(answer('person'), agents('signedIn'))).toBeUndefined()
  expect(planFirst(answer('policy'), agents('signedIn'))).toBeUndefined()
  expect(planFirst(answer('default'), agents('signedOut'))).toBeUndefined()
  expect(planFirst(answer('default'), undefined)).toBeUndefined()
  expect(planFirst(answer('default', 'nexus', ['nexus']), agents('signedIn'))).toBeUndefined()
})
