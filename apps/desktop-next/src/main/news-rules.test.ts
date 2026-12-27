import { expect, it } from 'vitest'
import type { News, SessionNews } from '@shared/news'
import { Deleted, Moments } from './news-rules'

const session = (id: string, change: Partial<SessionNews> = {}): SessionNews => ({ id, title: id, project: null, server: 'local', child: false, archived: false, busy: false, failed: false, error: null, stopped: false, prompts: [], waiting: 0, settling: false, actedAt: 0, ...change })
const asks = (id: string, prompt: string, change: Partial<SessionNews> = {}) => session(id, { prompts: [{ id: prompt, summary: '' }], waiting: 1, ...change })
const cloud = session('c', { server: 'cloud' })
const list = (sessions: SessionNews[], local = true, cloud = true): News => ({ loaded: { local, cloud, nexus: true }, sessions })

it('says which sessions were deleted, of a server that is here', () => {
  const deleted = new Deleted()
  deleted.read(list([session('a'), session('b'), cloud]), 'ana')
  expect(deleted.read(list([cloud], false), 'ana')).toEqual([])
  // It was deleted while the engine was away.
  expect(deleted.read(list([session('a'), cloud]), 'ana')).toEqual(['b'])
  // The last one of its server too.
  expect(deleted.read(list([cloud]), 'ana')).toEqual(['a'])
  expect(deleted.read(list([]), 'ana')).toEqual(['c'])
})

it('takes no session for deleted that another person does not see', () => {
  const deleted = new Deleted()
  deleted.read(list([session('a')]), 'ana')
  expect(deleted.read(list([session('b')]), 'bob')).toEqual([])
  expect(deleted.read(list([session('a')]), 'ana')).toEqual([])
  expect(deleted.read(list([]), 'ana')).toEqual(['a'])
})

it('tells of a request once, and of a new one after the engine was away', () => {
  const moments = new Moments()
  const hear = (news: News, person: string | null = 'ana') => moments.read(news, person, 0).map((one) => (one.kind === 'needsYou' ? one.prompt : one.kind))
  const settling = session('a', { settling: true })
  // There at the start: its words come a moment after the list.
  expect(hear(list([settling]))).toEqual([])
  expect(hear(list([asks('a', 'p1')]))).toEqual([])
  expect(hear(list([asks('a', 'p1'), asks('b', 'p2', { busy: true })]))).toEqual(['p2'])
  expect(hear(list([], false))).toEqual([])
  expect(moments.waits('a', 'p1')).toBe(true)
  expect(hear(list([settling, session('b', { settling: true })]))).toEqual([])
  expect(hear(list([asks('a', 'p1'), asks('b', 'p3')]))).toEqual(['p3'])
})

it('takes the list of another person as a start', () => {
  const moments = new Moments()
  moments.read(list([cloud]), 'ana', 0)
  expect(moments.read(list([asks('d', 'p', { server: 'cloud' })]), 'bob', 0)).toEqual([])
})
