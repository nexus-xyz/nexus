import { expect, test, vi } from 'vitest'
import type { Machine } from '@shared/nexus-kit/protocol/types'
import { machineList, steady, machineOf } from './watched'
import { sendingOf, startTook, usualMinutes } from './state'
import { lineOf, nowRow } from './words'

const machine = (more: Partial<Machine> & { id: string }): Machine => ({ name: 'otter', kind: 'cloud', state: 'ready', online: true, ...more })

test('the list comes whole, then by its changes, without bots and servers', () => {
  const list = machineList()
  expect(list({ kind: 'push', push: { reset: true, more: true, rows: [machine({ id: 'a' })] } })).toBeUndefined()
  expect(list({ kind: 'push', push: { rows: [machine({ id: 'b', bot: true }), machine({ id: 'c', kind: 'server' })] } })!.map(({ id }) => id)).toEqual(['a'])
  expect(list({ kind: 'push', push: { rows: [machine({ id: 'd' })], removed: ['a'] } })!.map(({ id }) => id)).toEqual(['d'])
  expect(list({ kind: 'push', push: { reset: true, rows: [] } })).toEqual([])
})

test('a start says its step, and a failure that cannot go again offers no retry', () => {
  const title = () => 'Fix it'
  const starting = machineOf(machine({ id: 'a', state: 'starting', session: 's', start: [{ kind: 'machine', startedAt: '2026-12-24T01:00:00Z', finishedAt: '2026-12-24T01:00:05Z' }, { kind: 'code', startedAt: '2026-12-24T01:00:05Z' }] }), title)
  expect(starting.title).toBe('Fix it')
  expect(lineOf(starting, 0)).toMatchObject({ text: 'Downloading the code', since: Date.parse('2026-12-24T01:00:05Z'), done: [{ text: 'Machine ready', took: 5000 }] })
  expect(lineOf(starting, 0, 2)?.detail).toBe('a start usually takes about 2 min')
  const failed = machineOf(machine({ id: 'a', state: 'failed', failure: { message: 'The setup script failed.', retry: false } }), title)
  expect(lineOf(failed, 0)).toEqual({ tone: 'failed', text: 'The setup script failed.' })
  expect(machineOf(machine({ id: 'a', state: 'sleeping', sleepReason: 'notEnabled' }), title).stopReason).toBe('not_enabled')
})

test('the start goes on after the machine is up, and ends with the agent', () => {
  const step = (kind: string, from: number, to?: number) => ({ kind, startedAt: new Date(from * 1000).toISOString(), ...(to && { finishedAt: new Date(to * 1000).toISOString() }) })
  const at = (start: object[], more = {}) => machineOf(machine({ id: 'a', start: start as Machine['start'], ...more }), () => '')
  expect(lineOf(at([step('machine', 1, 5), step('newer', 5, 6), step('setup', 6)]), 0)).toMatchObject({ text: 'Running the setup script', done: [{ text: 'Machine ready' }] })
  const done = at([step('machine', 1, 5), step('agent', 5, 91)])
  expect(lineOf(done, 0)).toBeUndefined()
  expect(startTook(done)).toBe(90_000)
  // The machine is up, and its session did not start.
  expect(lineOf(at([step('machine', 1, 5), step('setup', 5)], { failure: { message: 'The setup script failed.' } }), 0)).toEqual({ tone: 'failed', text: 'The setup script failed.' })
  expect([usualMinutes([60_000, 90_000]), usualMinutes([9e6, 60_000, 130_000, 100_000]), usualMinutes([1, 2, 3])]).toEqual([undefined, 2, 1])
})

test('a machine that slept while something ran says what and why', () => {
  const slept = (ignored: string) => lineOf(machineOf(machine({ id: 'a', state: 'sleeping', sleepReason: 'idle', work: [{ kind: 'command', label: 'npm test', ignored }] }), () => ''), 0)
  expect(slept('limit')).toMatchObject({ text: 'Fell asleep while npm test ran', wake: 'Wake', settings: true })
  expect(slept('limit')?.detail).toContain('longer than the maximum time')
  expect(slept('off')?.detail).toBe("Your settings don't let this keep a machine awake. Waking the machine doesn't continue it.")
  expect(slept('newer')?.detail).toBe("Waking the machine doesn't continue it.")
})

test('what keeps a machine awake shows in the list, the person first', () => {
  const row = (more: Partial<Machine>) => nowRow(machineOf(machine({ id: 'a', ...more }), () => 'x'), 0, () => '14:20')
  const work = [{ kind: 'command', label: 'npm run dev' }, { kind: 'turn', label: '' }, { kind: 'mcp', label: 'off', ignored: 'off' }]
  expect(row({ work })).toMatchObject({ state: 'Awake', line: 'Running: npm run dev and 1 more' })
  expect(row({ work, hold: { until: '2026-12-24T14:20:00Z' } })).toMatchObject({ state: 'Awake until 14:20' })
  expect(row({ hold: {} }).state).toBe('Awake until its session is archived')
})

test('an answer says that it wakes the machine first', () => {
  const words = (state: string) => sendingOf(machineOf(machine({ id: 'a', state }), () => ''))
  expect([words('sleeping'), words('ready'), sendingOf(undefined)]).toEqual(['Waking the machine, then sending…', 'Sending…', 'Sending…'])
})

test('a machine that is away for a moment is not told of', () => {
  vi.useFakeTimers()
  const seen: (boolean | undefined)[] = []
  const calm = steady((all) => seen.push(all[0]!.online))
  const one = { id: 'm', state: 'ready' } as never as Parameters<typeof calm.tell>[0][number]
  calm.tell([{ ...one, online: false }])
  vi.advanceTimersByTime(5_000)
  calm.tell([{ ...one, online: true }])
  calm.tell([{ ...one, online: false }])
  vi.advanceTimersByTime(15_000)
  expect(seen).toEqual([true, true, true, false])
  calm.end()
  vi.useRealTimers()
})
