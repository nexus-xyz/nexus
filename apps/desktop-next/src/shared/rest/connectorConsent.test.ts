import { describe, expect, it } from 'vitest'
import { returned, wholeList } from './connectorConsent'
import type { Connection } from './connections'

const account = (id: string, status: Connection['status'] = 'active', scope = 'user', connector = 'github'): Connection => ({ connector, account: id, label: id, scope, status })
const before = [account('a'), account('b', 'needs_reconnect')]
const add = { connector: 'github', scope: 'user', before } as const
const again = { ...add, reconnect: 'b' } as const

describe('what came back from a sign-in at a service', () => {
  it('is nothing while nothing changed, and never another scope, another service or an account that is stopped', () => {
    for (const asked of [add, again]) {
      expect(returned(asked, before)).toBeUndefined()
      expect(returned(asked, [...before, account('o', 'active', 'org'), account('l', 'active', 'user', 'linear'), account('n', 'suspended')])).toBeUndefined()
    }
  })
  it('is the account to reconnect only when that one works', () => {
    expect(returned(again, [account('a'), account('b')])).toMatchObject({ is: 'right', account: { account: 'b' } })
    expect(returned(again, [...before, account('c')])).toMatchObject({ is: 'other', account: { account: 'c' } })
    // Both came back: the one that was asked for counts.
    expect(returned(again, [account('c'), account('b')])).toMatchObject({ is: 'right', account: { account: 'b' } })
  })
  it('is a new account only when it was not there before, not even stopped', () => {
    expect(returned(add, [...before, account('c')])).toMatchObject({ is: 'right', account: { account: 'c' } })
    expect(returned(add, [account('a'), account('b')])).toMatchObject({ is: 'other', account: { account: 'b' } })
  })
})

describe('the list that proves it', () => {
  const row = { connector: 'github', scope: 'user', account: 'a', status: 'active' }
  const broken: object[] = [{ ...row, scope: null }, { ...row, status: 'odd' }, { ...row, account: ' a ' }, { ...row, suspended: null }, { ...row, connector: '' }]
  it.each(broken)('is not taken with a gap: %o', (one) => {
    expect(() => wholeList({ connections: [{ ...row, account: 'z' }, one] })).toThrow('incomplete')
  })
  it('is not taken with one account twice, or without a list', () => {
    expect(() => wholeList({ connections: [row, row] })).toThrow('incomplete')
    expect(() => wholeList({})).toThrow('incomplete')
    expect(wholeList({ connections: [row, { ...row, scope: 'org' }] })).toHaveLength(2)
  })
})
