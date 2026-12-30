import { useSyncExternalStore } from 'react'
import { defaultInterface } from '../surface'

// Features add themselves to the app from their own folder (features/<name>/register.ts). There is no shared list to
// edit. A second item with the same id is a mistake that fails in development and in tests. While hot reload runs a
// module again, the new item replaces its old one.

let reloading = false
import.meta.hot?.on('vite:beforeUpdate', () => void (reloading = true))
import.meta.hot?.on('vite:afterUpdate', () => void (reloading = false))

/** The registries an arrangement can change, as the prefix of an id: `tool:changes`. Public: docs/ARRANGEMENT.md. */
export type ArrangedRegistry = 'command' | 'tool' | 'menu' | 'slot' | 'rail'

/**
 * What a layout changes, by `<registry>:<id>`: entries it hides, and entries that come first in their registry, in this
 * order. An id with no prefix, an unknown prefix or an unknown id does nothing.
 */
export interface Arrangement {
  readonly hide?: readonly string[]
  readonly order?: readonly string[]
}

/** The ids of `name` among `<registry>:<id>`. */
const idsIn = (name: ArrangedRegistry, qualified: readonly string[] = []) => qualified.flatMap((one) => (one.startsWith(`${name}:`) ? [one.slice(name.length + 1)] : []))

type Entry = { id: string; order?: number; fixed?: true }

export interface Registry<T extends Entry> {
  add(item: T): void
  /** Also what the arrangement hides: something that is opened by its id opens. */
  get(id: string): T | undefined
  /** By `order`, then by id, as the arrangement shows them. The same array until something changes. */
  all(): readonly T[]
  use(): readonly T[]
  /** Everything, by `order` and id, with what the arrangement hides. */
  every(): readonly T[]
  useEvery(): readonly T[]
}

/**
 * What `arrangement` leaves of `sorted`. A `fixed` entry is never hidden and keeps its place; the others fill the
 * places between, those in `order` first.
 */
export function arrange<T extends Entry>(sorted: readonly T[], name: ArrangedRegistry, arrangement: Arrangement): readonly T[] {
  const hide = new Set(idsIn(name, arrangement.hide))
  const kept = sorted.filter((item) => item.fixed || !hide.has(item.id))
  const free = new Map(kept.filter((item) => !item.fixed).map((item) => [item.id, item]))
  const first = [...new Set(idsIn(name, arrangement.order))].flatMap((id) => free.get(id) ?? [])
  const moving = [...first, ...[...free.values()].filter((item) => !first.includes(item))]
  let at = 0
  return kept.map((item) => (item.fixed ? item : moving[at++]!))
}

/** What the registries show. In a window opened with the default interface, nothing. */
let arrangement: Arrangement | null = null
/** The person's own layer: what `setArrangement` was given last. */
let own: Arrangement | null = null
/** The worn colour theme's layout, under the person's own layer. */
let themed: Arrangement | null = null
const resets = new Set<() => void>()

/** Both at once: the theme's hides too, and the person's order comes first. A default-interface window wears neither. */
function worn() {
  arrangement = defaultInterface ? null : own && themed ?{ hide: [...(themed.hide ?? []), ...(own.hide ?? [])], order: [...(own.order ?? []), ...(themed.order ?? [])] } : (own ?? themed)
  for (const reset of resets) reset()
}

/** The person's own layer, exactly what `setArrangement` was given last. Not what the registries show, which other
 *  layers (a theme's layout) or the default interface can change. */
export const currentArrangement = () => own

/** Changes what the arranged registries show, at once and without a reload. `null`: the default interface, which a window opened with it keeps. */
export function setArrangement(next: Arrangement | null) {
  own = next
  worn()
}

/** The worn colour theme's layout, over the person's own arrangement (features/appearance/themeLayout.ts). `null`: no theme layout, so the person's own again. */
export function setThemeArrangement(next: Arrangement | null) {
  themed = next
  worn()
}

/** `name`: an arrangement can hide and order its entries. */
export function createRegistry<T extends Entry>(name?: ArrangedRegistry): Registry<T> {
  const items = new Map<string, T>()
  const listeners = new Set<() => void>()
  let sorted: readonly T[] | undefined
  let arranged: readonly T[] | undefined
  const every = () => (sorted ??= [...items.values()].sort((a, b) => (a.order ?? 100) - (b.order ?? 100) || (a.id < b.id ? -1 : 1)))
  const all = () => (arranged ??= name && arrangement ? arrange(every(), name, arrangement) : every())
  const subscribe = (listener: () => void) => {
    listeners.add(listener)
    return () => void listeners.delete(listener)
  }
  const changed = () => {
    arranged = undefined
    for (const listener of listeners) listener()
  }
  if (name) resets.add(changed)
  return {
    add(item) {
      if (items.has(item.id) && import.meta.env.DEV && !reloading) throw new Error(`Two things are registered as "${item.id}".`)
      items.set(item.id, item)
      sorted = undefined
      changed()
    },
    get: (id) => items.get(id),
    all,
    use: () => useSyncExternalStore(subscribe, all),
    every,
    useEvery: () => useSyncExternalStore(subscribe, every),
  }
}
