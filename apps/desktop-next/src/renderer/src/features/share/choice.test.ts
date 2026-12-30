import { describe, expect, it } from 'vitest'
import type { SharedNow } from '@shared/rest/share'
import { askOf, emailsIn, latestOf, startsWith, whoOf } from './choice'

const now: SharedNow = { id: 'art_1', version: 2, audience: 'public', teams: [], people: [], link: '/a/x', expiresAt: '2027-01-01T00:00:00Z', allowContinue: true }
const open = { blocked: {}, outsideMayContinue: true, domains: [], deniedDomains: [] }
const none = startsWith(undefined, '7d')

describe('sharing a session', () => {
  it('starts with nobody chosen, and sends nothing until somebody is', () => {
    expect(none).toMatchObject({ audience: undefined, allowContinue: false })
    expect(askOf(none, open)).toBe('Choose who can open it.')
    expect(askOf({ ...none, audience: 'teams' }, open)).toBe('Choose at least one team.')
    expect(askOf({ ...none, audience: 'people' }, open)).toBe('Choose at least one person.')
    expect(askOf({ ...none, audience: 'external' }, open)).toBe('Enter at least one email address.')
  })

  it('sends one audience that replaces the ones before it', () => {
    expect(askOf({ ...none, audience: 'org' }, open)).toEqual({ audience: 'org', allowContinue: false, replace: true })
    expect(askOf({ ...none, audience: 'teams', teams: ['core'], people: ['ana@example.com'], typed: 'x@y.co' }, open)).toEqual({ audience: 'teams', teams: ['core'], allowContinue: false, replace: true })
    expect(askOf({ ...none, audience: 'external', typed: 'Kim@Partner.com; kim@partner.com' }, open)).toMatchObject({ audience: 'external', people: ['kim@partner.com'] })
  })

  it('checks every outside address, including subdomains and exceptions', () => {
    const rules = { ...open, domains: ['Partner.example'], deniedDomains: ['Closed.partner.example'] }
    const ask = (typed: string, sharing = rules) => askOf({ ...none, audience: 'external', typed }, sharing)
    expect(ask('a@partner.example, b@EU.partner.example')).toMatchObject({ people: ['a@partner.example', 'b@eu.partner.example'] })
    expect(ask('a@partner.example, b@notpartner.example')).toBe('Your organization does not allow sharing with b@notpartner.example.')
    expect(ask('c@closed.partner.example')).toBe('Your organization does not allow sharing with c@closed.partner.example.')
    expect(ask('d@eu.closed.partner.example', { ...rules, domains: [] })).toBe('Your organization does not allow sharing with d@eu.closed.partner.example.')
  })

  it('sends nothing when one of the addresses is wrong', () => {
    expect(emailsIn('a@b.co, nope\nc@d')).toEqual({ emails: ['a@b.co'], wrong: ['nope', 'c@d'] })
    expect(askOf({ ...none, audience: 'external', typed: 'a@b.co, nope' }, open)).toBe('Not an email address: nope')
  })

  it("follows the organization's rules", () => {
    expect(askOf({ ...none, audience: 'public' }, { ...open, blocked: { public: 'No public links.' } })).toBe('No public links.')
    const closed = { ...open, outsideMayContinue: false }
    expect(askOf({ ...none, audience: 'public', allowContinue: true }, closed)).toMatchObject({ allowContinue: false })
    expect(askOf({ ...none, audience: 'org', allowContinue: true }, closed)).toMatchObject({ allowContinue: true })
  })

  it('ends a public link when it was asked to, and only a public link', () => {
    expect(askOf({ ...none, audience: 'public' }, open)).toMatchObject({ expiresIn: '7d' })
    expect(askOf({ ...none, audience: 'public', expiry: 'never' }, open)).toEqual({ audience: 'public', allowContinue: false, replace: true })
    expect(askOf({ ...none, audience: 'public', expiry: 'current' }, { ...open, now })).toMatchObject({ expiresAt: now.expiresAt })
    expect(askOf({ ...none, audience: 'org' }, open)).not.toHaveProperty('expiresIn')
  })

  it('shares the latest with the same people, and turns nothing off', () => {
    expect(latestOf(now, 'current')).toEqual({ audience: 'public', allowContinue: true, expiresAt: now.expiresAt })
    expect(latestOf({ ...now, audience: 'people', people: ['ana@example.com'] }, 'current')).toEqual({ audience: 'people', people: ['ana@example.com'], allowContinue: true })
  })

  it('says who can open it', () => {
    const known = { org: 'Acme', teams: [{ id: 'core', label: 'Core' }], people: [{ id: 'ana@example.com', label: 'Ana Lima' }] }
    const who = (audience: SharedNow['audience'], teams: string[] = [], people: string[] = []) => whoOf({ audience, teams, people }, known)
    expect([who('org'), who('public'), who('teams', ['core']), who('people', [], ['ana@example.com', 'kim@example.com']), who('external', [], ['a@b.co', 'c@d.co', 'e@f.co'])]).toEqual([
      'Anyone at Acme',
      'Anyone with the link',
      'Core',
      'Ana Lima and kim@example.com',
      '3 people by email',
    ])
  })
})
