import { describe, expect, it } from 'vitest'
import type { SessionRow } from '../nexus-kit/protocol/types'
import { movedInGroup, projectLetter, railOf, steppedGroup } from './rail'
import { emptyArrangement, type SidebarInput } from './sidebar'

const row = (id: string, more: Partial<SessionRow> = {}): SessionRow => ({
  id,
  kind: 'code',
  title: id,
  state: 'idle',
  busy: false,
  openPrompts: 0,
  queued: 0,
  where: { kind: 'local' },
  archived: false,
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
  ...more,
})

const input = (sessions: SessionRow[], arrangement = emptyArrangement()): SidebarInput => ({
  sessions,
  projects: [
    { id: 'app', name: '_website' },
    { id: 'api', name: 'api' },
  ],
  arrangement,
  query: '',
  now: Date.parse('2026-01-02T00:00:00Z'),
})

describe('the rail’s lists', () => {
  it('shows a filed session only in its section, with its project’s letter', () => {
    const arrangement = { ...emptyArrangement(), sections: [{ id: 'week', name: 'This week' }], inSection: { one: 'week' } }
    const { work, letters } = railOf(input([row('one', { project: 'app' }), row('two', { project: 'app' })], arrangement))
    expect(work.groups.map((group) => [group.key, group.rows.map((r) => r.id)])).toEqual([
      ['section:week', ['one']],
      ['gw:app', ['two']],
      ['gw:api', []],
    ].sort((a, b) => work.groups.findIndex((g) => g.key === a[0]) - work.groups.findIndex((g) => g.key === b[0])))
    expect(letters).toEqual({ one: 'W' })
  })

  it('lists every session that waits, also behind a fold', () => {
    const arrangement = { ...emptyArrangement(), folded: ['gw:app'] }
    expect(railOf(input([row('asks', { project: 'app', openPrompts: 1 }), row('rests', { project: 'app' })], arrangement)).waiting.map((r) => r.id)).toEqual(['asks'])
  })

  it('takes a letter from the first letter or digit', () => {
    expect(projectLetter('_opencode')).toBe('O')
    expect(projectLetter('--')).toBeUndefined()
  })

  it('moves a group a step, and a session inside its group, with pinned ones on top', () => {
    expect(steppedGroup(['a', 'b', 'c'], 'c', -1)).toEqual(['a', 'c', 'b'])
    expect(steppedGroup(['a', 'b'], 'a', -1)).toBeUndefined()
    const rows = railOf(input([row('a', { project: 'app', listing: { pinned: true, settled: false } }), row('b', { project: 'app' }), row('c', { project: 'app' })])).work.groups[0]!.rows
    expect(movedInGroup(rows, ['c'], 'a', false)).toEqual(['a', 'c', 'b'])
  })

})

describe('a session that waits on a request a row only counts', () => {
  const waits = row('waits', { project: 'app', busy: true, details: { openRequests: 1 } as SessionRow['details'] })

  it('reads as waiting for the person, in its place and under Needs input', () => {
    const { work, waiting } = railOf(input([waits, row('rests', { project: 'app' })]))
    expect(waiting.map((r) => r.id)).toEqual(['waits'])
    expect(work.needsYou).toBe(1)
    expect(work.groups.flatMap((group) => group.rows).find((r) => r.id === 'waits')).toMatchObject({ mark: 'you', state: 'Needs input' })
  })

  it('still does after its turn, and is not put away', () => {
    const settled = { ...emptyArrangement(), settled: ['waits'] }
    expect(railOf(input([{ ...waits, busy: false }], settled)).waiting.map((r) => r.id)).toEqual(['waits'])
  })
})

describe('Needs input', () => {
  it('holds what waits for the person, never a session that only finished', () => {
    const finished = row('finished', { project: 'app', attentionAt: '2026-12-24T02:00:00Z' })
    const rows = [finished, row('asks', { project: 'app', openPrompts: 1 }), row('broke', { project: 'app', state: 'failed' })]
    const { waiting, work } = railOf(input(rows, { ...emptyArrangement(), seen: { finished: 1 } }))
    expect(work.groups.flatMap((group) => group.rows).find((one) => one.id === 'finished')?.state).toBe('Finished, unread')
    expect(waiting.map((one) => one.id).sort()).toEqual(['asks', 'broke'])
  })

  it('holds a subsession that asks while its parent is done, which stays under the parent in Done', () => {
    const lead = row('lead', { project: 'app', listing: { pinned: false, settled: true } })
    const asks = row('asks', { project: 'app', parent: 'lead', openPrompts: 1 })
    const { waiting, work } = railOf(input([lead, asks]))
    expect(waiting.map((one) => one.id)).toEqual(['asks'])
    expect(work.settled.map(({ id, depth }) => [id, depth])).toEqual([['lead', 0], ['asks', 1]])
    expect(work.groups.flatMap((group) => group.rows).map((one) => one.id)).toEqual([])
  })
})
