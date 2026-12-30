import { expect, test } from 'vitest'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { type Puts, cardsOf, GO, largeOf, SHIP, wordOf } from './cards'

const NOW = Date.parse('2026-12-21T12:00:00Z')
const ago = (minutes: number) => new Date(NOW - minutes * 60_000).toISOString()
const row = (id: string, minutes: number, more: Partial<SessionRow> = {}): SessionRow =>
  ({ id, kind: 'code', title: id, state: 'running', busy: false, openPrompts: 0, queued: 0, where: { kind: 'local' }, archived: false, createdAt: ago(minutes + 60), updatedAt: ago(minutes), attentionAt: ago(minutes), listing: { pinned: false, settled: false }, ...more }) as SessionRow
/** The person last looked at every session three hours ago. */
const cards = (rows: SessionRow[], puts: Puts = {}, seen = Object.fromEntries(rows.map(({ id }) => [id, NOW - 180 * 60_000]))) => {
  const { needs, ready, later, done } = cardsOf(rows, { seen, puts, now: NOW })
  return Object.entries({ needs, ready, later, done }).flatMap(([list, all]) => all.map(({ session }) => `${list} ${session}`))
}

test('what waits longest is first, and what finished last is', () => {
  expect(cards([row('a', 5, { openPrompts: 1 }), row('b', 9, { openPrompts: 1 }), row('c', 8), row('d', 3)])).toEqual(['needs b', 'needs a', 'ready d', 'ready c'])
})

test('a request of the app counts as a question, and a failure needs the person', () => {
  expect(cards([row('a', 5, { details: { openRequests: 1 } as SessionRow['details'] }), row('b', 4, { state: 'failed' }), row('c', 3, { lastTurn: { state: 'failed' } })])).toEqual(['needs a', 'needs b', 'needs c'])
})

test('no card for what works, goes on by itself, is put away, or belongs to another session', () => {
  const none = [
    row('busy', 2, { busy: true }),
    row('starts', 2, { state: 'starting' }),
    row('child', 2, { parent: 'x' }),
    row('settled', 2, { listing: { pinned: false, settled: true } as SessionRow['listing'] }),
    row('limited', 2, { limited: {} as SessionRow['limited'] }),
    row('waits', 2, { background: { waits: true } as SessionRow['background'] }),
    row('archived', 2, { archived: true, openPrompts: 1 }),
    row('old', 60 * 24 * 8),
    row('new', 2, { createdAt: ago(2) }),
  ]
  expect(cards(none, {}, Object.fromEntries(none.map(({ id }) => [id, 0])))).toEqual([])
})

test('a question of a subsession has a card: it waits all the same', () => {
  expect(cards([row('child', 2, { parent: 'x', openPrompts: 1 })])).toEqual(['needs child'])
})

test('a session that the person looked at since, or that this device never met, has none', () => {
  expect(cards([row('a', 5)], {}, { a: NOW - 5 * 60_000 })).toEqual([])
  expect(cards([row('a', 5)], {}, {})).toEqual([])
})

test('a card that was put away comes back when the session moves again', () => {
  const put = (at: number, how: 'done' | 'kept') => ({ a: { at: NOW - at * 60_000, how, when: NOW } })
  expect(cards([row('a', 5)], put(5, 'done'))).toEqual(['done a'])
  expect(cards([row('a', 2)], put(5, 'done'))).toEqual(['ready a'])
  // Opened from its card, it stays although the person has seen the session.
  expect(cards([row('a', 5)], put(5, 'kept'), { a: NOW })).toEqual(['ready a'])
  expect(cards([row('a', 2)], put(5, 'kept'), { a: NOW })).toEqual([])
})

test('later holds until its time', () => {
  const until = (minutes: number) => ({ listing: { pinned: false, settled: false, snoozedUntil: ago(-minutes) } as SessionRow['listing'] })
  expect(cards([row('a', 5, until(90)), row('b', 5, { ...until(30), openPrompts: 1 }), row('c', 5, until(-1))])).toEqual(['ready c', 'later b', 'later a'])
})

test('the grid has no hole', () => {
  for (const count of [2, 4, 5, 7, 8, 10, 11]) expect(largeOf(count) % 2, `${count}`).toBe(0)
  for (const count of [3, 5, 6, 7, 8, 9, 10]) expect((count - largeOf(count)) % 3, `${count}`).toBe(0)
})

test('Ship is for work that changed something', () => {
  expect(wordOf({ changes: true, asks: true })).toBe(SHIP)
  expect(wordOf({ changes: false, asks: true })).toBe(GO)
  expect(wordOf({ changes: false, asks: false })).toBeUndefined()
})
