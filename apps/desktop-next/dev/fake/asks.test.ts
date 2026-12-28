import { expect, test } from 'vitest'
import { Asks } from './asks'

// The fake refuses what a server refuses (the protocol's scenarios 48 and 49).

const answer = (asks: Asks, request: string, kind: string, more = {}) => asks.answer({ call: 'answerSessionRequest', args: { session: 'cs_a', request, answer: { kind, ...more }, idempotencyKey: 'k' } })
const listed = (asks: Asks) => asks.onto({ id: 1, ok: {} }, { call: 'getSession', session: 'cs_a' }).ok as { requests: { id: string }[]; actions: { run: string }[] }
const code = (said: unknown) => (said as { error?: { code: string } }).error?.code

test('a request takes one answer, and one of its own kind', () => {
  const asks = new Asks()
  const pushed: string[] = []
  asks.watched(7, 'cs_a', (frame) => pushed.push(frame))
  asks.said('cs_a', 'ask to start, then ask to delete')
  const [start, remove] = listed(asks).requests
  expect(code(answer(asks, start!.id, 'approve'))).toBe('prompt_not_open')
  expect(code(answer(asks, remove!.id, 'here'))).toBe('prompt_not_open')
  expect(answer(asks, start!.id, 'here')).toEqual({ ok: {} })
  expect(code(answer(asks, start!.id, 'dismiss'))).toBe('prompt_not_open')
  expect(answer(asks, remove!.id, 'decline')).toEqual({ ok: {} })
  expect(listed(asks).requests).toEqual([])
  expect(JSON.parse(pushed.at(-1)!)).toMatchObject({ event: 'sessionRequests', sub: 7, payload: { session: 'cs_a', requests: [] } })
})

test('an undo works once, for the session that did it', () => {
  const asks = new Asks()
  asks.said('cs_a', 'archive for me')
  const [{ run }] = listed(asks).actions as [{ run: string }]
  const undo = (session: string) => asks.answer({ call: 'undoSessionAction', args: { session, run, idempotencyKey: 'k' } })
  expect(code(undo('cs_b'))).toBe('invalid_request')
  expect(undo('cs_a')).toEqual({ ok: {} })
  expect(code(undo('cs_a'))).toBe('invalid_request')
})
