import { describe, expect, it } from 'vitest'
import type { DirectorySession, SessionRow } from '@shared/nexus-kit/protocol/types'
import { elsewhere, matchIn, matchSessions } from './sessionMatch'
import { directoryTone } from '@/features/mentions'

let minute = 0
const row = (id: string, title: string, more: Partial<SessionRow> = {}) => ({ id, title, archived: false, updatedAt: new Date(Date.UTC(2026, 0, 1, 0, ++minute)).toISOString(), ...more }) as SessionRow
const none = { has: () => false }
const ids = (found: { row: SessionRow }[]) => found.map(({ row }) => row.id)

describe('the sessions that "@" offers', () => {
  it('puts a start of the title first, then a start of a word, then the rest, the newest first in each', () => {
    const rows = [row('word-old', 'Fix the dark theme'), row('start', 'Dark mode toggle'), row('inside', 'Undarkened room'), row('word-new', 'Add a dark-blue logo'), row('no', 'Rate limits')]
    expect(ids(matchSessions(rows, 'dark', { sideChats: none }))).toEqual(['start', 'word-new', 'word-old', 'inside'])
  })

  it('finds a session by its own name, and splits words at dots, dashes and underscores', () => {
    const rows = [row('named', 'Fix the login', { name: 'auth-work' }), row('dotted', 'release.notes_v2')]
    expect(ids(matchSessions(rows, 'work', { sideChats: none }))).toEqual(['named'])
    expect(matchIn('release.notes_v2', 'not')).toEqual({ tier: 1, from: 8, to: 11 })
  })

  it('never offers the session itself, a side chat or an archived one, and at most five', () => {
    const rows = [row('own', 'Plan a'), row('side', 'Plan b'), row('old', 'Plan c', { archived: true }), ...Array.from({ length: 7 }, (_, i) => row(`p${i}`, `Plan ${i}`))]
    const found = ids(matchSessions(rows, 'plan', { own: 'own', sideChats: new Set(['side']) }))
    expect(found).toEqual(['p6', 'p5', 'p4', 'p3', 'p2'])
  })

  it('adds the sessions of other computers that the lists do not have, after the listed ones of the same tier', () => {
    const away = (id: string, title: string) => ({ id, title, kind: 'local', reach: 'direct' }) as DirectorySession
    const listed = [row('here', 'Fix the login'), row('own', 'Fix the logo')]
    const directory = [away('here', 'Fix the login'), away('laptop', 'Fix the login page'), away('cloudy', 'Login flow'), away('none', 'Rate limits')]
    const others = elsewhere(directory, new Set(listed.map(({ id }) => id)))
    expect(others.map(({ id }) => id)).toEqual(['laptop', 'cloudy', 'none'])
    const found = matchSessions<SessionRow | DirectorySession>([...listed, ...others], 'log', { own: 'own', sideChats: none })
    expect(found.map(({ row }) => row.id)).toEqual(['cloudy', 'here', 'laptop'])
  })

  it('offers the three latest before anything is typed', () => {
    const rows = [row('a', 'One'), row('b', 'Two'), row('c', 'Three'), row('d', 'Four')]
    expect(ids(matchSessions(rows, '', { sideChats: none }))).toEqual(['d', 'c', 'b'])
  })

  it('colours the dot of a session elsewhere by the status its server gives', () => {
    expect(['running', 'waitingForInput', 'failed', 'idle', null].map(directoryTone)).toEqual(['working', 'waiting', 'failed', 'idle', 'idle'])
  })
})
