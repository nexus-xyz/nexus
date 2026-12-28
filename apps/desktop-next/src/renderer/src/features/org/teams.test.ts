import { describe, expect, it } from 'vitest'
import { addedText, badLevel, badSlug, slugOf, subtree } from './teamWords'

describe('teams', () => {
  it('makes a slug and checks what was typed', () => {
    expect(slugOf('Platform Team!')).toBe('platform-team')
    expect(badSlug('platform-2')).toBe('')
    expect(badSlug('-platform')).not.toBe('')
    expect(badLevel('')).toBe('')
    expect(badLevel('Team')).not.toBe('')
  })
  it('keeps a team from moving under itself', () => {
    const tree = [{ slug: 'eng', depth: 0 }, { slug: 'web', depth: 1 }, { slug: 'edge', depth: 2 }, { slug: 'ops', depth: 0 }]
    expect([...subtree(tree, 'eng')]).toEqual(['eng', 'web', 'edge'])
    expect([...subtree(tree, 'gone')]).toEqual([])
  })
  it('says when the person has yet to join', () => {
    expect(addedText({ pending: true, who: 'a@b.co', isDefault: false }, 'Core')).toContain('when they sign up')
    expect(addedText({ pending: false, who: 'a@b.co', isDefault: true }, 'Core')).toBe('Added a@b.co to Core; it is now their default team.')
  })
})
