import type { Run, RunEvent, RunSteps } from '@shared/rest/bots'
import { beforeEach, expect, test, vi } from 'vitest'
import { queryClient } from '@/services/query'
import { type Log, readAgain, readsOf, readSteps, readTalkAgain, sendTo } from './chatRuns'

const call = vi.hoisted(() => vi.fn())
vi.mock('@/services/platform', () => ({ call, on: () => () => {}, platform: () => ({ has: { desktop: true }, os: 'linux' }) }))

const event = (seq: number, kind = 'text'): RunEvent => ({ seq, at: 0, body: { kind } })
const page = (more: boolean, ...events: RunEvent[]): RunSteps => ({ kind: 'read', events, more })
beforeEach(() => {
  call.mockReset()
  queryClient.clear()
})

test('steps are read to the end, then only what is new', async () => {
  const asked: number[] = []
  const pages = [page(true, event(1), event(2)), page(false, event(3)), page(false, event(4))]
  const read = async (after: number) => (asked.push(after), pages.shift()!)
  const first = await readSteps('s', false, read)
  queryClient.setQueryData(['bot-steps', 's'], first)
  const next = await readSteps('s', true, read)
  expect(asked).toEqual([0, 2, 3])
  expect(next.events.map(({ seq }) => seq)).toEqual([1, 2, 3, 4])
  expect(next.late).toBe(1)
})

test('what was read stays when Gateway closes it later', async () => {
  queryClient.setQueryData<Log>(['bot-steps', 's'], { kind: 'read', events: [event(1)], late: 0 })
  expect(await readSteps('s', true, async () => ({ kind: 'closed', why: 'refused' }))).toMatchObject({ kind: 'read', events: [{ seq: 1 }] })
  expect(await readSteps('other', true, async () => ({ kind: 'closed', why: 'refused' }))).toMatchObject({ kind: 'closed', why: 'refused' })
})

test('a run is followed while it runs, and a little after', () => {
  const log = (late: number, ...events: RunEvent[]): Log => ({ kind: 'read', events, late })
  expect(readAgain({ status: 'running' }, log(0), true)).toBeTruthy()
  expect(readAgain({ status: 'done' }, log(1, event(1)), false)).toBeTruthy()
  expect(readAgain({ status: 'done' }, log(1, event(1, 'turnEnd')), false)).toBe(false)
  expect(readAgain({ status: 'done' }, log(3, event(1)), false)).toBe(false)
  expect(readAgain({ status: 'done' }, undefined, true)).toBe(false)
})

test('a message with no answer is sent again as the same one, and a refused one as a new one', async () => {
  const keys = () => call.mock.calls.filter(([name]) => name === 'bots.send').map(([, params]) => (params as { key: string }).key)
  call.mockRejectedValueOnce(new Error('No network'))
  queryClient.setQueryData(['bot-chat', 'b'], { runs: [] })
  await expect(sendTo('b', 'c', 'Go')).rejects.toThrow()
  call.mockRejectedValueOnce(Object.assign(new Error('No.'), { status: 409 }))
  await expect(sendTo('b', 'c', 'Go')).rejects.toThrow()
  call.mockResolvedValueOnce({ id: 'r1', status: 'queued' } as Run)
  await sendTo('b', 'c', 'Go')
  const [first, again, fresh] = keys()
  expect(again).toBe(first)
  expect(fresh).not.toBe(first)
  expect(queryClient.getQueryData<{ runs: Run[] }>(['bot-chat', 'b'])?.runs).toHaveLength(1)
})

const turn = (id: string, start: number | undefined, end?: number, status = 'done') => ({ id, status, sessions: [], turn: { generation: 2, session: 'talk', start, end } }) as unknown as Run

test('the turns of one conversation are one read, from the oldest that shows', () => {
  expect(readsOf([turn('c', undefined, undefined, 'running'), turn('b', 9, 12), turn('a', 4, 8)], undefined)).toEqual([{ session: 'talk', turns: true, live: false, from: 3, end: 12 }])
  expect(readsOf([turn('b', 9, undefined, 'running'), turn('a', 4, 8)], undefined)[0]).toMatchObject({ live: true, from: 3, end: 8 })
})

test('an earlier turn starts the reading over, and a later one goes on', async () => {
  const asked: number[] = []
  const read = async (after: number) => (asked.push(after), page(false, event(after + 1)))
  queryClient.setQueryData(['bot-steps', 's'], await readSteps('s', true, read, 8, 9))
  queryClient.setQueryData(['bot-steps', 's'], await readSteps('s', true, read, 8, 10))
  const over = await readSteps('s', true, read, 3, 10)
  expect(asked).toEqual([8, 9, 3])
  expect(over).toMatchObject({ from: 3, events: [{ seq: 4 }] })
})

test('a turn that ended between two reads is still read', () => {
  const log: Log = { kind: 'read', events: [event(8, 'turnEnd')], late: 3, from: 3, until: 8 }
  const at = { live: false, from: 3 }
  expect(readTalkAgain({ ...at, end: 8 }, log, false)).toBe(false)
  expect(readTalkAgain({ ...at, end: 12 }, log, false)).toBeTruthy()
  expect(readTalkAgain({ ...at, end: 12 }, { ...log, late: 1, until: 12 }, false)).toBeTruthy()
  // Its machine never sent the rest: it is not asked for ever.
  expect(readTalkAgain({ ...at, end: 12 }, { ...log, until: 12 }, false)).toBe(false)
  expect(readTalkAgain({ ...at, end: 12 }, log, true)).toBe(false)
})
