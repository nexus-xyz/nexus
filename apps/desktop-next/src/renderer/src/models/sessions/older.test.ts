import { describe, expect, it } from 'vitest'
import type { StoredEvent } from '@shared/nexus-kit/protocol/types'
import { beginsInTurn, startIn } from './older'

const log = (...events: Record<string, unknown>[]) => events.map((event, at) => ({ seq: at + 41, at: '2026-12-21T07:00:00Z', event })) as unknown as StoredEvent[]
const user = { kind: 'user', text: 'Hi' }
const start = { kind: 'turnStart', turnId: 'a' }
const end = { kind: 'turnEnd', turnId: 'a', status: 'completed' }
const text = { kind: 'text', id: 'm', text: 'Done' }
const tool = { kind: 'tool', id: 't', name: 'Bash', input: {} }
const result = { kind: 'toolResult', id: 't', output: 'ok' }

describe('where a part of the log can begin', () => {
  it('is the first message after the end of a turn', () => {
    expect(startIn(log(text, end, user, start, tool, result, end, user, start, text, end))).toBe(2)
  })
  it('is a turn that starts with no message', () => {
    expect(startIn(log(text, end, start, text, end))).toBe(2)
  })
  it('is not a message sent while the agent works, nor one with nothing known before it', () => {
    expect(startIn(log(user, start, text, user, text))).toBe(-1)
  })
  it.each([
    ['a queued message that the agent gets later', [end, user, start, { kind: 'queueDelivered', seq: 40 }, end, user, start], 5],
    ['a message in the part that is taken from the queue', [end, user, start, user, end, start, { kind: 'queueDelivered', seq: 44 }, end], 1],
    ['a rewind to before it', [end, user, start, end, { kind: 'rewind', before: 12 }, user, start, end, user, start], 8],
    ['the result of a call before it', [tool, end, user, start, result, end, user, start], 6],
    ['the answer to a request before it', [end, user, start, { kind: 'approvalResolved', requestId: 'r' }, end, user, start], 5],
    ['another session’s message before it', [end, user, start, { kind: 'inboxState', inboxId: 3, state: 'delivered' }, end, user, start], 5],
    ['the work of a sub-agent before it', [end, user, start, { ...tool, id: 'u', parent: 'old' }, end, user, start], 5],
  ])('is after %s', (_, events, at) => {
    expect(startIn(log(...events))).toBe(at)
  })
  it('is at the agent’s words inside a turn, after all that a later event is about', () => {
    const words = { ...text, id: 'n', text: 'Next' }
    expect(startIn(log(tool, text, result, tool, words, { ...tool, id: 'u' }, { ...result, id: 'u' }, words), true)).toBe(4)
    expect(startIn(log(tool, { ...text, parent: 't' }, { ...text, text: ' ' }, result), true)).toBe(-1)
  })
  it('knows when a part begins inside a turn', () => {
    expect(beginsInTurn(log(text, end, user))).toBe(true)
    expect(beginsInTurn(log(text, user))).toBe(true)
    expect(beginsInTurn(log(user, start, text))).toBe(false)
  })
})
