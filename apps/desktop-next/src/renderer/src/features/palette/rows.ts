import { matches, score } from '@shared/view-models'
import type { IconType } from '@/ui'

export interface Item {
  id: string
  label: string
  hint?: string
  keys?: string
  icon?: IconType
  /** More words it is found by. */
  words?: string
  run(): void
  /** The palette stays open: the row changes what it lists. */
  stays?: boolean
}
export interface Group {
  head: string
  items: Item[]
  /** How many show before the person types. None: all. */
  first?: number
  /** It shows only for what the person types. */
  typed?: boolean
  /** Its items are found and in order already. */
  ranked?: boolean
}

/** A first character that narrows the list (search.rs). */
export type Scope = 'all' | 'actions' | 'pages' | 'orgs'
const SCOPES: Record<string, Scope> = { '>': 'actions', '/': 'pages', '@': 'orgs' }

export function scoped(query: string): { scope: Scope; words: string } {
  const scope = SCOPES[query[0] ?? '']
  return scope ? { scope, words: query.slice(1).trim() } : { scope: 'all', words: query.trim() }
}

/** The rows of each group a search shows. */
export const PER_GROUP = 6

/** What `words` leaves of the groups: the best matches first in each, and no empty group. */
export function arrange(groups: readonly Group[], words: string, per = PER_GROUP): Group[] {
  return groups.flatMap((group) => {
    if (!words) return group.typed || group.items.length === 0 ? [] : [{ ...group, items: group.items.slice(0, group.first) }]
    if (group.ranked) return group.items.length ? [{ ...group, items: group.items.slice(0, per) }] : []
    const items = group.items
      .filter((item) => matches(words, [item.label, item.hint ?? '', item.words ?? '']))
      .map((item) => ({ item, by: score(item.label, words) ?? -1 }))
      .sort((a, b) => b.by - a.by)
      .slice(0, per)
      .map(({ item }) => item)
    return items.length ? [{ ...group, items }] : []
  })
}

/** Gateway's hits join the groups of the same name, after what this device has, and leave out what it lists already. */
export function joined(local: readonly Group[], found: readonly Group[]): Group[] {
  const listed = new Set(local.flatMap((group) => group.items.map((item) => item.id)))
  const all = local.map((group) => ({ ...group, items: [...group.items] }))
  for (const group of found) {
    const items = group.items.filter((item) => !listed.has(item.id))
    const same = all.find((one) => one.head === group.head)
    if (same) same.items.push(...items)
    else if (items.length) all.push({ ...group, items })
  }
  return all
}

/** Where Tab takes the selection: the first row of the next group, and round again. Shift+Tab goes back. */
export function nextGroup(sizes: readonly number[], at: number, back = false): number {
  const starts = sizes.map((_, i) => sizes.slice(0, i).reduce((sum, size) => sum + size, 0))
  if (starts.length === 0) return 0
  const here = starts.findLastIndex((start) => start <= at)
  return starts[(here + (back ? -1 : 1) + starts.length) % starts.length]!
}
