import type { Sidebar, SidebarGroup, SidebarRow } from '@shared/view-models'

// Rows stay where they are while the pointer is over the list, so a click never lands on a row that just moved there.
// What a row says still changes, and a new one takes its own place.

/** `next`'s items, with the ones `was` had in their old order. */
function still<T>(was: readonly T[], next: readonly T[], id: (item: T) => string): T[] {
  const places = new Map(was.map((item, at) => [id(item), at]))
  const known = next.filter((item) => places.has(id(item))).sort((a, b) => places.get(id(a))! - places.get(id(b))!)
  let at = 0
  return next.map((item) => (places.has(id(item)) ? known[at++]! : item))
}

const byId = (row: SidebarRow) => row.id
const rows = (was: readonly SidebarRow[] | undefined, next: SidebarRow[]) => still(was ?? [], next, byId)

export function held(was: Sidebar, next: Sidebar): Sidebar {
  const groups = new Map(was.groups.map((group) => [group.key, group]))
  return {
    ...next,
    groups: still(was.groups, next.groups, (group: SidebarGroup) => group.key).map((group) => ({ ...group, rows: rows(groups.get(group.key)?.rows, group.rows) })),
    ...(next.apart && { apart: { ...next.apart, rows: rows(was.apart?.rows, next.apart.rows) } }),
    snoozed: rows(was.snoozed, next.snoozed),
    settled: rows(was.settled, next.settled),
    archived: rows(was.archived, next.archived),
  }
}
