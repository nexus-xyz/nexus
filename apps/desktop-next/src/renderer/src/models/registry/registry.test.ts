import { describe, expect, it } from 'vitest'
import { createRegistry } from './registry'

describe('a registry', () => {
  it('refuses a second item with the same id', () => {
    const registry = createRegistry<{ id: string }>()
    registry.add({ id: 'changes' })
    expect(() => registry.add({ id: 'changes' })).toThrow('registered as "changes"')
  })
})
