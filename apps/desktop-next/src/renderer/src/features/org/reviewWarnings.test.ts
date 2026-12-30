import { expect, it } from 'vitest'
import { whoFixes } from './reviewWarnings'

const warning = { text: 'Comments are not posted.', who: 'owner_or_admin', fix: 'Allow comments on pull requests.' }

it('says who can make a saved choice run', () => {
  expect(whoFixes(warning, { owner: false, admin: true })).toBe('You can fix this: Allow comments on pull requests.')
  expect(whoFixes(warning, { owner: false, admin: false })).toBe('An owner or admin can fix this: Allow comments on pull requests.')
  // An admin who may not change the settings of Review cannot do what only an owner can.
  expect(whoFixes({ ...warning, who: 'owner' }, { owner: false, admin: true })).toMatch(/^An owner can/)
  expect(whoFixes({ ...warning, who: 'operator' }, { owner: true, admin: true })).toMatch(/^Nexus can/)
  expect(whoFixes({ ...warning, fix: '' }, { owner: true, admin: true })).toBeUndefined()
})
