import { expect, test } from 'vitest'
import { GatewayError } from '@shared/gateway'
import { readAwake, readMachines, wake } from '@shared/rest/cloud'
import { choices, lineOf, minutesLabel, nowRow } from './words'

const NOW = Date.parse('2026-12-23T12:00:00Z')
const machine = (fields: object) => readMachines({ machines: [{ id: 'cm_1', title: 'Fix the login', ...fields }] })[0]!
const line = (fields: object) => lineOf(machine(fields), NOW)
const row = (fields: object) => nowRow(machine(fields), NOW, (at) => new Date(at).toISOString().slice(11, 16))

test('a machine that is up says nothing', () => {
  expect(line({ state: 'ready' })).toBeUndefined()
})

test('a machine still going to sleep is not called asleep', () => {
  expect(line({ state: 'stopping' })).toMatchObject({ text: 'Going to sleep · send a message to wake it', wake: 'Wake' })
})

test('a machine on its way says what it waits for', () => {
  expect(line({ state: 'queued', queuedUntil: '2026-12-23T12:03:30Z' })?.text).toBe('Waiting for a machine (about 4 min)')
  expect(line({ state: 'queued' })?.text).toBe('Waiting for a machine')
  expect(line({ state: 'starting' })?.text).toBe('Waking the machine')
  expect(line({ state: 'sleeping', stopReason: 'resize' })?.text).toBe('Restarting on a bigger machine')
})

test('a machine that sleeps or failed can be woken, one that is gone cannot', () => {
  expect(line({ state: 'sleeping' })).toMatchObject({ tone: 'asleep', wake: 'Wake' })
  expect(line({ state: 'failed', error: 'No room.' })).toMatchObject({ text: 'No room.', wake: 'Try again' })
  expect(line({ state: 'gone' })?.wake).toBeUndefined()
})

test('a machine the budget stopped is not woken by a message, and one that does not answer is said', () => {
  expect(line({ state: 'sleeping', stopReason: 'budget' })).toMatchObject({ text: 'Stopped: the cloud budget is used up', wake: 'Wake' })
  expect(line({ state: 'sleeping', stopReason: 'budget' })?.detail).toContain("won't wake")
  expect(line({ state: 'sleeping', stopReason: 'not_enabled' })?.wake).toBeUndefined()
  expect(line({ state: 'ready', hostOnline: false })?.text).toBe("The machine isn't responding")
})

test('the list says when a machine sleeps and why', () => {
  expect(row({ state: 'ready' })).toMatchObject({ state: 'Awake', action: 'sleep' })
  expect(row({ state: 'ready', sleepAt: NOW + 7.2 * 60_000 })).toMatchObject({ state: 'Sleeps in 8 min', tone: 'soon' })
  expect(row({ state: 'ready', sleepAt: NOW + 16 * 60_000 }).state).toBe('Awake')
  expect(row({ state: 'sleeping', stopReason: 'idle', sleepingSince: '2026-12-23T11:20:00Z', nextRunAt: '2026-12-23T18:00:00Z' })).toMatchObject({ line: 'Wakes at 18:00', more: 'Slept at 11:20 when idle. Wakes at 18:00 for a scheduled run.', action: 'wake' })
  expect(row({ state: 'sleeping', stopReason: 'idle', sleepingSince: '2026-12-23T11:20:00Z' })).toMatchObject({ line: undefined, more: 'Slept at 11:20 when idle.' })
  expect(row({ state: 'new-state' }).action).toBeUndefined()
})

test('machines read from a bare list too, and one without an id is left out', () => {
  expect(readMachines([{ id: 'a' }, { name: 'b' }])).toHaveLength(1)
  expect(readMachines([{ id: 'a', managedBy: null }, { id: 'b', managedBy: 'bot_conversation' }]).map(({ id }) => id)).toEqual(['a'])
  expect(machine({}).online).toBeUndefined()
})

test('settings take the default for what Gateway leaves out', () => {
  const read = readAwake({ keeps: { browser: false }, defaults: { sleepAfterMinutes: 5, answerWaitMinutes: 15 } })
  expect(read).toMatchObject({ sleepAfterMinutes: null, orgSleepMinutes: 5, answerWaitMinutes: 15, taskHoldMinutes: 240, holdMaxMinutes: 1440 })
  expect(read.keeps).toMatchObject({ browser: false, commands: true })
})

test('choices stop at the limit and keep a value set elsewhere', () => {
  expect(choices([5, 30, 240], 45, 60)).toEqual([5, 30, 45])
  expect([0, 30, 60, 90, 240].map(minutesLabel)).toEqual(['Off', '30 min', '1 hour', '90 min', '4 hours'])
})

test('a wake waits out a sleep in progress, and says so when it does not end', async () => {
  const stopping = () => Promise.reject(new GatewayError('no', 503, 'cloud_machine_stopping', null))
  let asked = 0
  await wake(() => (++asked < 3 ? stopping() : Promise.resolve()), 1_000, 1)
  expect(asked).toBe(3)
  await expect(wake(stopping, 0, 1)).rejects.toThrow('still going to sleep')
  await expect(wake(() => Promise.reject(new GatewayError('Over budget.', 402, 'over_budget', null)))).rejects.toThrow('Over budget.')
})
