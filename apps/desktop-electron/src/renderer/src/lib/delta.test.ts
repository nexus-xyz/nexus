import { describe, expect, it } from 'vitest'
import { applyDelta } from './delta'

describe('applyDelta', () => {
  it('replaces the draft when there is no offset', () => {
    expect(applyDelta('old', { text: 'new' })).toBe('new')
  })
  it('keeps the first offset UTF-16 units, then appends', () => {
    expect(applyDelta('héllo 👋 wor', { text: 'world', offset: 9 })).toBe('héllo 👋 world')
  })
  it('keeps the draft for an empty text with an offset', () => {
    expect(applyDelta('same', { text: '', offset: 2 })).toBe('same')
  })
  it('removes the draft for an empty text without an offset', () => {
    expect(applyDelta('gone', { text: '' })).toBeNull()
  })
})
