// The order of a sidebar list and how much of it shows. A port of crates/nexus-view-models/src/lists.rs.

/** Sorts by each key in turn. False comes before true. */
export function sortedBy<T>(items: readonly T[], keys: (item: T) => readonly (string | number | boolean)[]): T[] {
  return items
    .map((item) => ({ item, keys: keys(item) }))
    .sort((a, b) => {
      for (let at = 0; at < a.keys.length; at++) {
        const [left, right] = [a.keys[at]!, b.keys[at]!]
        if (left !== right) return left < right ? -1 : 1
      }
      return 0
    })
    .map(({ item }) => item)
}

/** `items` in the person's own `order`. Pinned first, then what `order` does not name, as it came, then the rest. */
export function arrange<T>(items: readonly T[], order: readonly string[], pinned: (item: T) => boolean, key: (item: T) => string): T[] {
  const rank = new Map<string, number>()
  order.forEach((name, at) => rank.has(name) || rank.set(name, at + 1))
  return sortedBy(items, (item) => [!pinned(item), rank.get(key(item)) ?? 0])
}

/**
 * The order after the `dragged` ones were dropped on `target`, before it or `after` it. `listed` is the order on
 * screen. Undefined: nothing moves.
 */
export function movedAll(listed: readonly string[], dragged: readonly string[], target: string, after: boolean): string[] | undefined {
  if (dragged.length === 0 || dragged.includes(target) || !listed.includes(target)) return undefined
  const order = listed.filter((id) => !dragged.includes(id))
  order.splice(order.indexOf(target) + (after ? 1 : 0), 0, ...dragged)
  return order.length === listed.length && order.every((id, at) => id === listed[at]) ? undefined : order
}

/** `order` with each id that only `before` names put back after the one it followed there. */
export function keepMissing(before: readonly string[], order: readonly string[]): string[] {
  const next = [...order]
  before.forEach((id, at) => {
    if (next.includes(id)) return
    const previous = before.slice(0, at).findLast((one) => next.includes(one))
    next.splice(previous === undefined ? 0 : next.indexOf(previous) + 1, 0, id)
  })
  return next
}

/** The sessions a project lists before "Show N more". */
export const PER_PROJECT = 5

/** Which rows show, and how many wait behind "Show N more". A row to `keep` shows past the first `per` too. */
export function limited(keep: readonly boolean[], expanded: boolean, per = PER_PROJECT): { shown: boolean[]; hidden: number } {
  if (expanded || keep.length <= per) return { shown: keep.map(() => true), hidden: 0 }
  let room = per - keep.filter(Boolean).length
  const shown = keep.map((kept) => kept || room-- > 0)
  return { shown, hidden: shown.filter((shows) => !shows).length }
}

/** Sections and projects in the person's one mixed order. New ones go to the end, sections before projects. */
export function mixed(saved: readonly string[], sections: readonly string[], projects: readonly string[]): string[] {
  const all = [...sections, ...projects]
  const kept = [...new Set(saved)].filter((key) => all.includes(key))
  return [...kept, ...all.filter((key) => !kept.includes(key))]
}

/** What a section is named by in the person's order and folds. */
export const sectionKey = (id: string) => `section:${id}`
/** The same for a project. */
export const projectKey = (id: string) => `gw:${id}`
