import { beforeEach, expect, it, vi } from 'vitest'

// Every open window wears the same work mode and background. Another window's write reaches this one through the
// storage's event (`onOtherWindow`), as the color theme does; here a map stands in for the storage.

const storage = vi.hoisted(() => ({ disk: new Map<string, unknown>(), heard: [] as ((key: string) => void)[] }))
vi.mock('@/services/persist', async (real) => ({
  ...(await real<object>()),
  readJson: (key: string, fallback: unknown, valid?: (v: unknown) => boolean) => {
    const value = storage.disk.get(key)
    return value === undefined || (valid && !valid(value)) ? fallback : value
  },
  writeJson: (key: string, value: unknown) => (storage.disk.set(key, value), true),
  onOtherWindow: (listener: (key: string) => void) => void storage.heard.push(listener),
}))

const { useBackground } = await import('@/features/backgrounds')
const { currentArrangement, setArrangement } = await import('@/models/registry')
const { MODES, useMode } = await import('./modes')

/** Another window writes `key`. */
const otherWindow = (key: string, value: unknown) => {
  storage.disk.set(key, value)
  for (const listener of storage.heard) listener(key)
}

beforeEach(() => {
  otherWindow('work-mode', {})
  otherWindow('background', {})
})

it("wears the mode another window chose, without a reload, and its None puts back that window's layout", () => {
  otherWindow('work-mode', { mode: 'chat', before: { arrangement: null, background: 'none' } })
  expect(useMode.getState().mode).toBe('chat')
  expect(currentArrangement()).toBe(MODES.chat.arrangement)
  const theirs = { hide: ['tool:artifacts'] }
  otherWindow('work-mode', { layout: theirs })
  expect(useMode.getState().mode).toBeUndefined()
  expect(currentArrangement()).toEqual(theirs)
})

it('takes the default interface when another window restores it', () => {
  setArrangement(MODES.review.arrangement)
  otherWindow('work-mode', { mode: 'review', before: { arrangement: null, background: 'none' } })
  otherWindow('work-mode', {})
  expect(currentArrangement()).toBeNull()
  expect(useMode.getState()).toEqual({})
})

it('wears the background another window chose, without a reload', () => {
  otherWindow('background', { pick: 'meadow', strength: 'bold', motion: false, coloured: true, themeScene: false })
  expect(useBackground.getState()).toEqual({ pick: 'meadow', strength: 'bold', motion: false, coloured: true, themeScene: false })
  otherWindow('background', {})
  expect(useBackground.getState()).toEqual({ pick: 'none', strength: 'normal', motion: true, coloured: false, themeScene: true })
})

it('hears nothing of other keys', () => {
  otherWindow('work-mode', { mode: 'research', before: { arrangement: null, background: 'none' } })
  otherWindow('microphone', { id: 'a', name: 'A' })
  expect(useMode.getState().mode).toBe('research')
})
