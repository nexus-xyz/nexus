import { useSyncExternalStore } from 'react'

// Features add themselves to the app from their own folder (features/<name>/register.ts). There is no shared list to
// edit. A second item with the same id is a mistake that fails in development and in tests. While hot reload runs a
// module again, the new item replaces its old one.

let reloading = false
import.meta.hot?.on('vite:beforeUpdate', () => void (reloading = true))
import.meta.hot?.on('vite:afterUpdate', () => void (reloading = false))

export interface Registry<T extends { id: string; order?: number }> {
  add(item: T): void
  get(id: string): T | undefined
  /** By `order`, then by id. The same array until something is added. */
  all(): readonly T[]
  use(): readonly T[]
}

export function createRegistry<T extends { id: string; order?: number }>(): Registry<T> {
  const items = new Map<string, T>()
  const listeners = new Set<() => void>()
  let sorted: readonly T[] | undefined
  const all = () => (sorted ??= [...items.values()].sort((a, b) => (a.order ?? 100) - (b.order ?? 100) || (a.id < b.id ? -1 : 1)))
  const subscribe = (listener: () => void) => {
    listeners.add(listener)
    return () => void listeners.delete(listener)
  }
  return {
    add(item) {
      if (items.has(item.id) && import.meta.env.DEV && !reloading) throw new Error(`Two things are registered as "${item.id}".`)
      items.set(item.id, item)
      sorted = undefined
      for (const listener of listeners) listener()
    },
    get: (id) => items.get(id),
    all,
    use: () => useSyncExternalStore(subscribe, all),
  }
}
