import { expect, test } from 'vitest'
import { goesWithResume, resume } from '@shared/nexus-kit/protocol/waiting'
import type { HeldBy } from '@shared/nexus-kit/protocol/types'
import { resumable, toSend } from './resume'
import { pillWords } from './crewTree'
import { Timeline } from '@/models/sessions/timeline'
import { cutByClosing, withoutWaiting } from './conversation'
import fixture from '@shared/view-models/fixtures/waiting.json'

test.each(fixture.cases)('$name', ({ held, heldBy, goes, working, limited, expect: at }: { held: boolean[]; heldBy?: (string | null)[]; goes?: boolean[]; working?: boolean; limited?: boolean; expect: number | null }) => {
  const waiting = held.map((held, at) => ({ held, heldBy: heldBy?.[at] as HeldBy | null | undefined }))
  expect(resume(waiting, working ?? false, limited ?? false)).toBe(at ?? undefined)
  if (goes) expect(waiting.map(goesWithResume)).toEqual(goes)
})

const nobody = () => false
const queue = (...held: boolean[]) => held.map((one, at) => ({ turn: `t${at}`, held: one }))

test('the send-now key sends the first waiting message into the running turn, held or not', () => {
  expect(toSend(queue(false, false), true, false, true, nobody)).toBe('t0')
  expect(toSend(queue(true, false), true, false, true, nobody)).toBe('t0')
  expect(toSend(queue(), true, false, true, nobody)).toBeUndefined()
})

test('a plain Enter in an empty box sends nothing while the agent works, and resumes once it rests', () => {
  expect(toSend(queue(true), true, false, false, nobody)).toBeUndefined()
  expect(toSend(queue(false, true), false, false, false, nobody)).toBe('t1')
  expect(toSend(queue(false), false, false, true, nobody)).toBeUndefined()
})

test('Resume and Enter pass over what the person paused themselves', () => {
  const first = ({ turn }: { turn: string }) => turn === 't0'
  // Theirs is first in line, then a Stop holds the rest: the next one goes, and theirs stays.
  expect(resumable(queue(true, true, true), false, false, first)).toBe('t1')
  expect(toSend(queue(true, true), false, false, false, first)).toBe('t1')
  // Only theirs is left: there is no Resume, and Enter sends nothing.
  expect(resumable(queue(true), false, false, first)).toBeUndefined()
  expect(toSend(queue(true), false, false, false, first)).toBeUndefined()
  expect(toSend(queue(true), false, false, true, first)).toBeUndefined()
  // The same with the send-now key while the agent works.
  expect(toSend(queue(true, false), true, false, true, first)).toBe('t1')
  expect(toSend(queue(true), true, false, true, first)).toBeUndefined()
})

test('the top bar counts the sub-agents and the commands the agent waits on, and goes once none is left', () => {
  expect(pillWords(1, [{ kind: 'shell', waits: true }])).toBe('1 agent and 1 command running')
  expect(pillWords(0, [{ kind: 'shell', waits: true }])).toBe('1 command running')
  expect(pillWords(0, [{ kind: 'shell', waits: false }])).toBeUndefined()
  expect(pillWords(0, [])).toBeUndefined()
})

test('a message that waits is in the queue alone, and in the conversation once the agent has it', () => {
  const events = [{ kind: 'user', text: 'slow' }, { kind: 'turnStart', turnId: 'a' }, { kind: 'user', text: 'and then this' }, { kind: 'turnEnd', turnId: 'a', status: 'interrupted' }, { kind: 'read', seq: 3 }]
  const timeline = new Timeline()
  const read = (upTo: number) => timeline.read(events.slice(0, upTo).map((event, at) => ({ seq: at + 1, at: '2026-12-23T07:00:00Z', event })) as never)
  const texts = (queue: { text: string }[]) => withoutWaiting(timeline.rows, queue).flatMap((row) => (row.kind === 'user' ? [row.text] : []))
  read(4)
  expect(texts([{ text: 'and then this' }])).toEqual(['slow'])
  // The same words as an earlier message hide only the one that waits.
  expect(texts([{ text: 'slow' }])).toEqual(['slow', 'and then this'])
  read(5)
  // Let go after the stop, it comes after the turn that stopped.
  expect(timeline.rows.map(({ kind }) => kind)).toEqual(['user', 'end', 'user'])
  expect(texts([])).toEqual(['slow', 'and then this'])
})

test('a turn that Nexus closing cut waits for the person, until it goes on or they write', () => {
  const cut = (...more: Record<string, unknown>[]) => {
    const timeline = new Timeline()
    const events = [{ kind: 'user', text: 'slow' }, { kind: 'turnStart', turnId: 'a' }, { kind: 'user', text: 'waits' }, ...more]
    timeline.read(events.map((event, at) => ({ seq: at + 1, at: '2026-12-26T07:00:00Z', event })) as never)
    return cutByClosing(timeline.rows)
  }
  const end = (turnId: string, status = 'interrupted') => ({ kind: 'turnEnd', turnId, status })
  const closed = { kind: 'notice', text: 'Nexus closed while this session was working.', noticeKind: { type: 'cut', by: 'closed' } }
  expect(cut(end('a'), closed)).toBe(true)
  // In either order, and from an engine that says no kind.
  expect(cut({ kind: 'notice', text: 'Stopped when Nexus quit.' }, end('a'))).toBe(true)
  expect(cut(end('a'), closed, { kind: 'notice', text: 'x', noticeKind: { type: 'resumed', after: 'restart' } }, { kind: 'turnStart', turnId: 'b' })).toBe(false)
  expect(cut(end('a'), closed, { kind: 'user', text: 'go on' }, { kind: 'turnStart', turnId: 'b' })).toBe(false)
  expect(cut(end('a'), closed, { kind: 'turnStart', turnId: 'b' }, end('b', 'success'))).toBe(false)
  // The person's own stop, a failed turn and a computer that shut down keep Continue.
  expect(cut(end('a'))).toBe(false)
  expect(cut(end('a', 'error'))).toBe(false)
  expect(cut(end('a'), { ...closed, noticeKind: { type: 'cut', by: 'machineStop' } })).toBe(false)
})
