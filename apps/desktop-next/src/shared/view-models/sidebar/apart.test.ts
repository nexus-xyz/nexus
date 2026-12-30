import { describe, expect, it } from 'vitest'
import type { SessionRow } from '../../nexus-kit/protocol/types'
import { railOf } from '../rail'
import { emptyArrangement, sidebarOf, type SidebarInput } from '.'

const day = (at: number) => `2026-01-0${at}T00:00:00Z`
const row = (id: string, at: number, more: Partial<SessionRow> = {}): SessionRow => ({
  id,
  kind: 'code',
  title: id,
  state: 'idle',
  busy: false,
  openPrompts: 0,
  queued: 0,
  where: { kind: 'cloud' },
  project: null,
  agent: 'nexus',
  archived: false,
  createdAt: day(at),
  updatedAt: day(at),
  ...more,
})
const input = (sessions: SessionRow[], more: Partial<SidebarInput> = {}): SidebarInput => ({ sessions, projects: [], arrangement: emptyArrangement(), query: '', now: Date.parse(day(9)), apart: (one) => one.agent === 'nexus', ...more })
const list = (sessions: SessionRow[], more: Partial<SidebarInput> = {}) => sidebarOf(input(sessions, more))
const ids = (rows: readonly { id: string }[] | undefined) => rows?.map(({ id }) => id)
const five = [row('a', 1), row('b', 2), row('c', 3), row('d', 4), row('e', 5)]

describe('the sessions set apart', () => {
  it('are in no group, newest first, three of them before "Show more"', () => {
    const { apart, groups } = list([...five, row('mine', 6, { agent: 'claude' })])
    expect([ids(apart?.rows), apart?.hidden]).toEqual([['e', 'd', 'c'], 2])
    expect(groups.map((group) => [group.name, ids(group.rows)])).toEqual([['General', ['mine']]])
  })

  it('have a "Show less" only when it would hide some', () => {
    const arrangement = { ...emptyArrangement(), showAll: ['nexus'] }
    const cut = (sessions: SessionRow[]) => [list(sessions).apart?.cut, list(sessions, { arrangement }).apart?.cut]
    expect(cut(five)).toEqual([true, true])
    expect(cut(five.slice(0, 3))).toEqual([false, false])
    // Each one that works stays in sight, so there is nothing to hide.
    expect(cut(five.map((one) => ({ ...one, busy: true })))).toEqual([false, false])
  })

  it('show the one on screen, also an old one', () => {
    expect(ids(list(five, { open: 'a' }).apart?.rows)).toEqual(['e', 'd', 'a'])
  })

  it('leave the ones the person filed in a section of theirs there', () => {
    const arrangement = { ...emptyArrangement(), sections: [{ id: 'week', name: 'Week' }], inSection: { a: 'week', b: 'default' } }
    const { apart, groups } = list([row('a', 1), row('b', 2)], { arrangement })
    expect(ids(apart?.rows)).toEqual(['b'])
    expect(groups.map((group) => [group.key, ids(group.rows)])).toEqual([['section:week', ['a']]])
  })

  it('say what asks the most while they are folded', () => {
    const arrangement = { ...emptyArrangement(), folded: ['nexus'] }
    expect(list([row('a', 1, { openPrompts: 1 }), row('b', 2, { busy: true })], { arrangement }).apart?.mark).toBe('you')
  })

  it('are still in "Needs input"', () => {
    expect(ids(railOf(input([row('a', 1, { openPrompts: 1 }), row('b', 2)])).waiting)).toEqual(['a'])
  })

  it('are found by a search, past a fold and the three', () => {
    const arrangement = { ...emptyArrangement(), folded: ['nexus'] }
    const { apart, groups } = list(five, { arrangement, query: 'a' })
    expect([ids(apart?.rows), apart?.folded, groups]).toEqual([['a'], false, []])
  })
})
