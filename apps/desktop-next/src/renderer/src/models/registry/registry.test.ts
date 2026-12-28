import { afterEach, describe, expect, it, vi } from 'vitest'
import { arrange, createRegistry, setArrangement } from './registry'

// `use` outside of React: the registry's subscription, to see what it tells.
let subscribed: ((listener: () => void) => () => void) | undefined
vi.mock('react', () => ({
  useSyncExternalStore: (subscribe: (listener: () => void) => () => void, get: () => unknown) => ((subscribed = subscribe), get()),
}))

type Item = { id: string; order?: number; fixed?: true }
const ids = (items: readonly Item[]) => items.map(({ id }) => id)
const filled = (name?: 'tools') => {
  const registry = createRegistry<Item>(name)
  for (const item of [{ id: 'files', order: 20 }, { id: 'changes', order: 10 }, { id: 'settings', order: 30, fixed: true as const }, { id: 'browser', order: 30 }, { id: 'agents' }]) registry.add(item)
  return registry
}

afterEach(() => setArrangement(null))

describe('a registry', () => {
  it('refuses a second item with the same id', () => {
    const registry = createRegistry<{ id: string }>()
    registry.add({ id: 'changes' })
    expect(() => registry.add({ id: 'changes' })).toThrow('registered as "changes"')
  })

  it('without a layout, keeps its order: by `order`, then by id, the same array each time', () => {
    const registry = filled('tools')
    expect(ids(registry.all())).toEqual(['changes', 'files', 'browser', 'settings', 'agents'])
    expect(registry.all()).toBe(registry.all())
    expect(registry.every()).toBe(registry.all())
  })

  it('hides and orders what a layout says, and ignores ids it does not know', () => {
    const registry = filled('tools')
    setArrangement({ hide: ['files', 'nowhere'], order: { tools: ['agents', 'nowhere', 'browser', 'agents'] } })
    expect(ids(registry.all())).toEqual(['agents', 'browser', 'settings', 'changes'])
    // What is hidden is still there for whoever opens it by its id, and for the palette.
    expect(registry.get('files')?.id).toBe('files')
    expect(ids(registry.every())).toEqual(['changes', 'files', 'browser', 'settings', 'agents'])
  })

  it('never hides or moves a fixed entry', () => {
    const registry = filled('tools')
    setArrangement({ hide: ['settings'], order: { tools: ['agents', 'settings'] } })
    expect(registry.all()[3]?.id).toBe('settings')
    setArrangement({ hide: ['changes', 'files', 'browser'] })
    expect(ids(registry.all())).toEqual(['settings', 'agents'])
    const many = [{ id: 'a', fixed: true as const }, { id: 'b' }, { id: 'c', fixed: true as const }, { id: 'd' }]
    expect(ids(arrange(many, 'menus', { order: { menus: ['d', 'c', 'a'] } }))).toEqual(['a', 'd', 'c', 'b'])
  })

  it('leaves a registry without a name as it is', () => {
    const registry = filled()
    setArrangement({ hide: ['files'], order: { tools: ['agents'] } })
    expect(ids(registry.all())).toEqual(['changes', 'files', 'browser', 'settings', 'agents'])
  })

  it('tells who reads it when the layout changes, with no reload', () => {
    const registry = filled('tools')
    registry.use()
    const told = vi.fn()
    subscribed!(told)
    setArrangement({ hide: ['browser'] })
    expect(told).toHaveBeenCalledTimes(1)
    expect(ids(registry.all())).not.toContain('browser')
    setArrangement(null)
    expect(told).toHaveBeenCalledTimes(2)
    expect(registry.all()).toBe(registry.every())
  })
})
