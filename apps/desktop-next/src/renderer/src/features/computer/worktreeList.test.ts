import { expect, it } from 'vitest'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { worktreesOf } from './worktreeList'

const NOW = Date.parse('2026-12-25T12:00:00Z')
const row = (id: string, days: number, more: object = {}, details: object = {}) =>
  ({ id, title: id, project: 'p', busy: false, archived: false, updatedAt: new Date(NOW - days * 86_400_000).toISOString(), ...more, details: { status: 'idle', worktree: { branch: `nexus/${id}`, base: 'origin/main' }, ...details } }) as unknown as SessionRow
const shown = (...rows: SessionRow[]) => worktreesOf(rows, NOW).map(({ session, unused }) => [session, unused])

it('puts unused ones first, the oldest of them first, and says why', () => {
  expect(shown(row('new', 0), row('old', 20), row('gone', 3, { archived: true }), row('week', 7))).toEqual([
    ['old', 'Not used for 20 days'],
    ['gone', 'Session archived'],
    ['new', undefined],
    ['week', undefined],
  ])
})

it('never calls one unused while something works in it', () => {
  expect(shown(row('a', 30, { busy: true }), row('b', 30, {}, { status: 'waiting' }), row('c', 30, { archived: true, background: { tasks: 1 } }))).toEqual([['a', undefined], ['b', undefined], ['c', undefined]])
})

it('leaves out sessions without one, and removed ones', () => {
  expect(shown(row('a', 1, {}, { worktree: null }), row('b', 1, {}, { worktree: { branch: 'x', base: 'main', removed: true } }))).toEqual([])
})

it('counts one that sessions share once, in use while one of them needs it', () => {
  const shared = { worktree: { branch: 'nexus/one', base: 'main' } }
  expect(shown(row('a', 30, { archived: true }, shared), row('b', 2, {}, shared))).toEqual([['b', undefined]])
  expect(shown(row('a', 30, {}, shared), row('b', 1, { archived: true }, shared))).toEqual([['a', 'Not used for 30 days']])
})
