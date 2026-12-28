import { describe, expect, it } from 'vitest'
import { addressesOf, fold } from './find'

describe('finding a setting', () => {
  it('folds case and accents', () => {
    expect(fold('Revisión')).toBe('revision')
    expect(fold('Ĝpt')).toBe('gpt')
  })
  it('knows the old addresses', () => {
    expect(addressesOf('budgets')).toEqual([{ section: 'usage-limits' }, { section: 'usage' }])
    expect(addressesOf('keys')).toEqual([{ section: 'api-keys' }])
    expect(addressesOf('members', 'invite')).toEqual([{ section: 'members', row: 'invite' }])
  })
  it('follows a row that went to another page', () => {
    expect(addressesOf('appearance', 'show-online')).toEqual([{ section: 'privacy', row: 'show-online' }])
    // `app` was the name of this page before.
    expect(addressesOf('app', 'shortcut')).toEqual([{ section: 'shortcuts', row: 'shortcut' }])
    expect(addressesOf('appearance', 'theme')).toEqual([{ section: 'appearance', row: 'theme' }])
  })
})
