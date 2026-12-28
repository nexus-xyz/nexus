import { expect, it } from 'vitest'
import { savedOf } from './saved'

const row = (id: string, extra: object = {}, server = 'cloud') => [id, { row: { id, title: id, updatedAt: '2026-12-23T10:00:00Z', project: null, preview: 'secret words', ...extra } as never, server: server as 'cloud' }] as const

it('keeps the titles of one server’s list, without archived ones and side chats', () => {
  const sessions = new Map([row('a', { details: { sideChats: [{ id: 'side' }] } }), row('b', { archived: true }), row('side'), row('l', {}, 'local')])
  const next = savedOf('cloud', { sessions, projects: [{ id: 'p', name: 'site', server: 'cloud' }, { id: 'q', name: 'mine', server: 'local' }] as never })
  // Where the person worked last, for the first New session of the next start.
  const worked = savedOf('cloud', { sessions: new Map([row('a', { project: 'p', actedAt: '2026-12-23T11:00:00Z' })]), projects: [] })
  expect(worked.sessions).toEqual([{ id: 'a', title: 'a', server: 'cloud', project: 'p', at: Date.parse('2026-12-23T11:00:00Z') }])
  expect(next).toEqual({ sessions: [{ id: 'a', title: 'a', server: 'cloud' }], projects: [{ id: 'p', name: 'site', server: 'cloud' }] })
})
