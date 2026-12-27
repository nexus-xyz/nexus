import { expect, it, vi } from 'vitest'
import type { WatchItem } from '@shared/nexus-kit/protocol/client'
import type { Schedule, SchedulesChanged } from '@shared/nexus-kit/protocol/types'

const engine = vi.hoisted(() => ({ push: (_: unknown) => {}, start: () => {} }))
vi.mock('./change', () => ({ ask: vi.fn() }))
vi.mock('./scope', async () => ({ scopedStore: (await import('zustand')).create, onScopeReset: (reset: () => void) => void (engine.start = reset) }))
vi.mock('@/services/platform', () => ({ platform: () => ({ has: { localEngine: true } }) }))
vi.mock('@/services/core', () => ({
  core: () => ({
    hello: () => ({ features: ['schedules'] }),
    statusChanges: (on: (status: { kind: string }) => void) => (on({ kind: 'up' }), () => {}),
    watchSchedules: (on: (item: unknown) => void) => ((engine.push = on), { end() {} }),
  }),
}))
const { useSchedules } = await import('./schedules')

it('takes no schedules for "none" only once the engine knows whose they are', () => {
  engine.start()
  const push = (push: SchedulesChanged) => engine.push({ kind: 'push', push } as WatchItem<SchedulesChanged>)
  push({ reset: true, schedules: [], personUnknown: true })
  expect(useSchedules.getState()).toMatchObject({ list: [], loaded: true, unsure: true })
  // Each push says it anew.
  push({ reset: true, schedules: [{ id: 'sch_1' } as Schedule] })
  expect(useSchedules.getState()).toMatchObject({ list: [{ id: 'sch_1' }], unsure: false })
})
