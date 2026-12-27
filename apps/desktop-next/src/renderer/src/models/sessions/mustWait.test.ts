import { afterEach, beforeEach, expect, it, vi } from 'vitest'

const live = vi.hoisted(() => ({ now: undefined as { turn?: string; queue: { turn: string; text: string; held?: boolean }[] } | undefined }))
vi.mock('./live', () => ({ liveNow: () => live.now, lastSeen: () => undefined }))
const { seeMustWait, useMustWait } = await import('./outbox')

beforeEach(() => void vi.useFakeTimers())
afterEach(() => void vi.useRealTimers())
const line = [{ turn: 'q1', text: 'now' }, { turn: 'q2', text: 'later' }]
const says = (after: typeof live.now) => {
  useMustWait.setState({}, true)
  live.now = { turn: 't1', queue: line }
  seeMustWait('s', 'q1')
  live.now = after
  vi.runAllTimers()
  return useMustWait.getState()
}

it('says of a message sent now that still waits: this agent reads it after its turn', () => {
  expect(says({ turn: 't1', queue: line })).toEqual({ q1: true })
})

it('says nothing when the agent took it, a new turn runs, a Stop keeps it, or the session is closed', () => {
  expect(says({ turn: 't1', queue: line.slice(1) })).toEqual({})
  expect(says({ turn: 't2', queue: line })).toEqual({})
  expect(says({ turn: 't1', queue: [{ ...line[0]!, held: true }] })).toEqual({})
  expect(says(undefined)).toEqual({})
})
