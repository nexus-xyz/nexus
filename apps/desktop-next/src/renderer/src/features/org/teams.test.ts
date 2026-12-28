import { describe, expect, it } from 'vitest'
import { addedText, badLevel, badSlug, defaultTeamLabel, memberFacts, roleLabel, slugOf, spendLabel, subtree } from './teamWords'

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
  it('says a member role, spend and default team in one line', () => {
    expect(roleLabel(true)).toBe('Lead')
    expect(roleLabel(false)).toBe('Member')
    expect(defaultTeamLabel(false, true, false)).toBe('This team')
    expect(defaultTeamLabel(true, false, true)).toBe('This team, when they join')
    expect(defaultTeamLabel(true, false, false)).toBe('–')
    expect(spendLabel(undefined)).toBe('–')
    expect(spendLabel(12.4)).toBe('$12.40')
    expect(memberFacts({ lead: true, pending: false, isDefault: true, home: false, spentUsd: 12.4 })).toEqual([
      { key: 'role', label: 'Role', value: 'Lead' },
      { key: 'spent', label: 'Spent, 30 days', value: '$12.40' },
      { key: 'default', label: 'Default team', value: 'This team' },
    ])
    expect(memberFacts({ lead: false, pending: true, isDefault: false, home: true })).toEqual([
      { key: 'role', label: 'Role', value: 'Member' },
      { key: 'default', label: 'Default team', value: 'This team, when they join' },
    ])
    expect(memberFacts({ lead: false, pending: false, isDefault: false, home: false })).toEqual([{ key: 'role', label: 'Role', value: 'Member' }])
  })
})
