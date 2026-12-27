import { expect, test, vi } from 'vitest'

const started: string[] = []
let stopped = 0
let changed = () => {}
const prefs = { keepAwake: true, keepAwakeSessions: {}, keepDisplayOn: false }

vi.mock('electron', () => ({ powerSaveBlocker: { start: (kind: string) => started.push(kind), stop: () => (stopped += 1) } }))
vi.mock('./news', () => ({ holdsAwake: (_: unknown, keepAwake: boolean) => keepAwake, onNews: () => {}, sessions: () => [] }))
vi.mock('./prefs', () => ({ prefs: () => prefs, onPrefs: (update: () => void) => (changed = update) }))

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
