import { describe, expect, it } from 'vitest'
import { addedText, badLevel, badSlug, defaultTeamLabel, memberFacts, pendingTeams, roleLabel, slugOf, spendLabel, subtree } from './teamWords'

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
  it('names the teams of a pending person, and keeps the short name of one that is gone', () => {
    const teams = [{ slug: 'platform', name: 'Platform' }, { slug: 'core-2', name: 'Core' }]
    const entry = (team: string, more = {}) => ({ team, lead: false, home: false, ...more })
    expect(pendingTeams([entry('platform', { home: true }), entry('core-2', { lead: true })], teams)).toBe('Platform, Core (lead) · Default team: Platform')
    expect(pendingTeams([entry('old-team', { home: true })], teams)).toBe('old-team · Default team: old-team')
    expect(pendingTeams([entry('platform')], teams)).toBe('Platform')
  })
  it('tells two teams with one name apart by their short names', () => {
    const teams = [{ slug: 'core-1', name: 'Core' }, { slug: 'core-2', name: 'Core' }, { slug: 'ops', name: 'Ops' }]
    expect(pendingTeams([{ team: 'core-1', lead: true, home: false }, { team: 'core-2', lead: false, home: true }], teams)).toBe(
      'Core (core-1) (lead), Core (core-2) · Default team: Core (core-2)',
    )
    expect(pendingTeams([{ team: 'ops', lead: false, home: false }], teams)).toBe('Ops')
  })
  it('cuts a very long team name and lists the first four of many', () => {
    const long = 'A'.repeat(50)
    expect(pendingTeams([{ team: 'long', lead: false, home: false }], [{ slug: 'long', name: long }])).toBe(`${'A'.repeat(39)}…`)
    const teams = Array.from({ length: 6 }, (_, i) => ({ slug: `team-${i}`, name: `Team ${i}` }))
    const entries = teams.map((team, i) => ({ team: team.slug, lead: i === 1, home: i === 4 }))
    expect(pendingTeams(entries, teams)).toBe('Team 0, Team 1 (lead), Team 2, Team 3 and 2 more · Default team: Team 4')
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
