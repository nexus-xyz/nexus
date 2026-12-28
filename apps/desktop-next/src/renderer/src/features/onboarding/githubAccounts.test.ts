import { expect, test } from 'vitest'
import { countOf, needOf, ownAccount } from './githubAccounts'

const repo = { fullName: 'acme/web', branch: 'main', private: true, account: 'acme', url: '' }
const app = { configured: true, installUrl: 'https://github.example/apps/nexus', repositories: [repo] }
const mine = { connector: 'github', account: 'a', label: 'sam', scope: 'user', status: 'active' as const }

test('first the repositories, then the person, and then nothing', () => {
  const none = { ...app, repositories: [] }
  expect(needOf(none, undefined, true)).toBe('repositories')
  expect(needOf(app, undefined, true)).toBe('account')
  expect(needOf(app, mine, true)).toBe('nothing')
  // Signed in to GitHub already, and nothing picked there yet.
  expect(needOf(none, mine, true)).toBe('repositories')
})
test('who cannot pick repositories is asked only for their own account', () => {
  const none = { ...app, repositories: [] }
  expect(needOf(none, undefined, false)).toBe('account')
  expect(needOf(none, mine, false)).toBe('admin')
  expect(needOf({ ...none, configured: false }, undefined, true)).toBe('not-set-up')
})
test('the organization’s account, and one that stopped, are not the person’s', () => {
  expect(ownAccount([{ ...mine, scope: 'org' }, { ...mine, status: 'needs_reconnect' as const }])).toBeUndefined()
  expect(ownAccount([{ ...mine, connector: 'linear' }, mine])).toBe(mine)
  expect([countOf(1), countOf(4)]).toEqual(['1 repository', '4 repositories'])
})
