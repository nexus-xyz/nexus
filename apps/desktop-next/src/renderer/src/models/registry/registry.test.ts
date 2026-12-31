import { afterEach, describe, expect, it, vi } from 'vitest'
import { arrange, createRegistry, currentArrangement, setArrangement } from './registry'

// `use` outside of React: the registry's subscription, to see what it tells.
let subscribed: ((listener: () => void) => () => void) | undefined
vi.mock('react', () => ({
  useSyncExternalStore: (subscribe: (listener: () => void) => () => void, get: () => unknown) => ((subscribed = subscribe), get()),
}))

type Item = { id: string; order?: number; fixed?: true }
const ids = (items: readonly Item[]) => items.map(({ id }) => id)
const filled = (name?: 'tool') => {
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
    const registry = filled('tool')
    expect(ids(registry.all())).toEqual(['changes', 'files', 'browser', 'settings', 'agents'])
    expect(registry.all()).toBe(registry.all())
    expect(registry.every()).toBe(registry.all())
  })

  it('hides and orders what a layout says, and ignores ids it does not know', () => {
    const registry = filled('tool')
    setArrangement({ hide: ['tool:files', 'tool:nowhere'], order: ['tool:agents', 'tool:nowhere', 'tool:browser', 'tool:agents'] })
    expect(ids(registry.all())).toEqual(['agents', 'browser', 'settings', 'changes'])
    // What is hidden is still there for whoever opens it by its id, and for the palette.
    expect(registry.get('files')?.id).toBe('files')
    expect(ids(registry.every())).toEqual(['changes', 'files', 'browser', 'settings', 'agents'])
  })

  it('reads only ids of its own registry: no prefix or another one does nothing', () => {
    const registry = filled('tool')
    setArrangement({ hide: ['files', 'rail:files', 'tools:files', 'nowhere:files', ':files', 'tool:'], order: ['agents', 'menu:agents', 'command:agents'] })
    expect(ids(registry.all())).toEqual(['changes', 'files', 'browser', 'settings', 'agents'])
  })

  it('never hides or moves a fixed entry', () => {
    const registry = filled('tool')
    setArrangement({ hide: ['tool:settings'], order: ['tool:agents', 'tool:settings'] })
    expect(registry.all()[3]?.id).toBe('settings')
    setArrangement({ hide: ['tool:changes', 'tool:files', 'tool:browser'] })
    expect(ids(registry.all())).toEqual(['settings', 'agents'])
    const many = [{ id: 'a', fixed: true as const }, { id: 'b' }, { id: 'c', fixed: true as const }, { id: 'd' }]
    expect(ids(arrange(many, 'menu', { order: ['menu:d', 'menu:c', 'menu:a'] }))).toEqual(['a', 'd', 'c', 'b'])
  })

  it('leaves a registry without a name as it is', () => {
    const registry = filled()
    setArrangement({ hide: ['tool:files'], order: ['tool:agents'] })
    expect(ids(registry.all())).toEqual(['changes', 'files', 'browser', 'settings', 'agents'])
  })

  it('tells who reads it when the layout changes, with no reload', () => {
    const registry = filled('tool')
    registry.use()
    const told = vi.fn()
    subscribed!(told)
    setArrangement({ hide: ['tool:browser'] })
    expect(told).toHaveBeenCalledTimes(1)
    expect(ids(registry.all())).not.toContain('browser')
    setArrangement(null)
    expect(told).toHaveBeenCalledTimes(2)
    expect(registry.all()).toBe(registry.every())
  })

  it("gives back the person's own layer, exactly what it was given, whatever the registries do", () => {
    // Work modes compare against it (features/appearance/modes.ts). A theme's layout must never show up in it.
    expect(currentArrangement()).toBeNull()
    const own = { hide: ['tool:files'] }
    setArrangement(own)
    const registry = filled('tool')
    registry.add({ id: 'late' })
    registry.all()
    expect(currentArrangement()).toBe(own)
    setArrangement(null)
    expect(currentArrangement()).toBeNull()
  })
})
