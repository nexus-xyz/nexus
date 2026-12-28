import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { Status } from './core'

const tries = { cloud: 0, local: 0 }
const says: Record<string, (status: Status) => void> = {}
vi.stubGlobal('__APP_VERSION__', '1')
vi.mock('./platform', () => ({ platform: () => ({ core: (server: string) => server }) }))
vi.mock('./limits', () => ({
  Limits: class {
    on = (transport: string) => transport
    calls = () => {}
  },
  PatientClient: class {
    forget = () => {}
    constructor(
      _: unknown,
      private readonly server: 'cloud' | 'local',
    ) {}
    statusChanges = (tell: (status: Status) => void) => (says[this.server] = tell)
    hello = () => undefined
    reconnect = () => void tries[this.server]++
  },
}))
const { core, onCloudRefused, reconnectCore } = await import('./core')
const REFUSED: Status = { kind: 'stopped', code: 1008, error: { type: 'permission_error', code: 'core_socket_off', message: '' } }
const HOUR = 3_600_000
const heard: boolean[] = []
onCloudRefused((refused) => heard.push(refused))

beforeEach(() => {
  vi.useFakeTimers()
  core('cloud')
  core('local')
  Object.assign(tries, { cloud: 0, local: 0 })
  heard.length = 0
})
afterEach(() => {
  reconnectCore(true)
  vi.useRealTimers()
})

it('asks a cloud that refuses the organization once an hour, and this computer as before', () => {
  says.cloud!(REFUSED)
  expect(heard).toEqual([true])
  for (let n = 0; n < 5; n++) reconnectCore()
  expect(tries).toEqual({ cloud: 0, local: 5 })
  vi.advanceTimersByTime(HOUR - 1)
  expect(tries.cloud).toBe(0)
  vi.advanceTimersByTime(1)
  expect(tries.cloud).toBe(1)
  // It is still no: another hour.
  says.cloud!({ kind: 'connecting' })
  says.cloud!(REFUSED)
  vi.advanceTimersByTime(HOUR)
  expect(tries.cloud).toBe(2)
  // Open.
  says.cloud!({ kind: 'connecting' })
  says.cloud!({ kind: 'up' })
  // Told once, though it was refused twice.
  expect(heard).toEqual([true, false])
  reconnectCore()
  expect(tries.cloud).toBe(3)
})

it('asks at once in another organization, and after a computer slept past the hour', () => {
  says.cloud!(REFUSED)
  reconnectCore(true)
  expect(tries.cloud).toBe(1)
  expect(heard).toEqual([true, false])
  says.cloud!(REFUSED)
  // The timer stood still with the computer.
  vi.setSystemTime(Date.now() + HOUR)
  reconnectCore()
  expect(tries.cloud).toBe(2)
})

it('a server that is down is not one that refuses', () => {
  says.cloud!({ kind: 'waiting', code: 1006, retryInMs: 1000 })
  says.cloud!({ kind: 'stopped', code: 1008, error: { type: 'permission_error', code: 'forbidden', message: '' } })
  expect(heard).toEqual([])
  reconnectCore()
  expect(tries.cloud).toBe(1)
})
