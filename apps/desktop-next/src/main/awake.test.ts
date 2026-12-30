import { expect, test, vi } from 'vitest'
import type { SessionNews } from '@shared/news'

const started: string[] = []
let stopped = 0
let changed = () => {}
const prefs = { keepAwake: true, keepAwakeSessions: {}, keepDisplayOn: false, keepAwakeRemote: false }

vi.mock('electron', () => ({ powerSaveBlocker: { start: (kind: string) => started.push(kind), stop: () => (stopped += 1) }, powerMonitor: { isOnBatteryPower: () => false, on: () => {} } }))
vi.mock('./news', () => ({
  holdsAwake: (_: unknown, keepAwake: boolean) => keepAwake,
  localAtWork: (all: readonly SessionNews[]) => all.filter(({ server, busy, child }) => server === 'local' && busy && !child),
  onNews: () => {},
  sessions: () => [],
}))
vi.mock('./prefs', () => ({ prefs: () => prefs, onPrefs: (update: () => void) => (changed = update) }))
vi.mock('./remoteOn', () => ({ remoteOn: () => false, onRemoteOn: () => {} }))

test('the hold follows the display choice', async () => {
  const { startAwake } = await import('./awake')
  startAwake()
  changed()
  changed()
  prefs.keepDisplayOn = true
  changed()
  expect(started).toEqual(['prevent-app-suspension', 'prevent-display-sleep'])
  expect(stopped).toBe(1)
  prefs.keepAwake = false
  changed()
  expect([started.length, stopped]).toEqual([2, 2])
})

test('Remote control holds the computer for a turn, and with its setting while on power', async () => {
  const { remoteHolds } = await import('./awake')
  const turn = [{ server: 'local', busy: true, child: false }] as SessionNews[]
  // A phone's turn is not cut by idle sleep, also with "keep awake" off.
  expect(remoteHolds(turn, true, false, false)).toBe(true)
  expect(remoteHolds([], true, false, true)).toBe(false)
  // The setting holds it the whole time, but not on battery.
  expect(remoteHolds([], true, true, true)).toBe(true)
  expect(remoteHolds([], true, true, false)).toBe(false)
  // Off, Remote control holds nothing.
  expect(remoteHolds(turn, false, true, true)).toBe(false)
})
