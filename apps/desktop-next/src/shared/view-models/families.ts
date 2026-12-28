// Linked sessions in a tree: the order, what a parent says of the rows under it, and what a fold hides.
// A port of crates/nexus-view-models/src/families.rs and crates/nexus-session-types/src/session_tree.rs.

export interface Link {
  id: string
  parent: string | undefined
  project: string
}

export interface TreeRow<T> {
  row: T
  /** 0 at the top level. */
  depth: number
}

/**
 * Parents before their children. Roots and siblings keep the input order. A session whose parent is not listed, or is
 * in another project, stays at the top. Each one appears once, even in a cycle.
 */
export function sessionTree<T>(rows: readonly T[], linkOf: (row: T) => Link): TreeRow<T>[] {
  const links = new Map(rows.map((row) => [linkOf(row).id, linkOf(row)]))
  const children = new Map<string, T[]>()
  const roots: T[] = []
  for (const row of rows) {
    const { id, parent, project } = linkOf(row)
    if (parent !== undefined && parent !== id && links.get(parent)?.project === project) {
      const siblings = children.get(parent)
      if (siblings) siblings.push(row)
      else children.set(parent, [row])
    } else roots.push(row)
  }
  const tree: TreeRow<T>[] = []
  const visited = new Set<string>()
  const visit = (first: T) => {
    const stack: TreeRow<T>[] = [{ row: first, depth: 0 }]
    for (let next = stack.pop(); next; next = stack.pop()) {
      const { id } = linkOf(next.row)
      if (visited.has(id)) continue
      visited.add(id)
      tree.push(next)
      for (const child of (children.get(id) ?? []).toReversed()) stack.push({ row: child, depth: next.depth + 1 })
    }
  }
  roots.forEach(visit)
  // A damaged list can hold a cycle with no root.
  rows.forEach(visit)
  return tree
}

/** What a parent's row says about its subsessions. */
export interface Family {
  /** Its subsessions listed one level down. */
  children: number
  /** One anywhere under it waits on the person. */
  needsYouBelow: boolean
}

export const NO_FAMILY: Family = { children: 0, needsYouBelow: false }

export interface Fact {
  depth: number
  waits: boolean
  folded: boolean
}

/** For each row of a tree, whether it shows and what it says of its family. A folded parent still counts its own. */
export function drawnFamilies(rows: readonly Fact[]): { shows: boolean; family: Family }[] {
  const families: Family[] = rows.map(() => ({ ...NO_FAMILY }))
  /** The rows above the current one that it sits under, nearest last. */
  const above: number[] = []
  rows.forEach(({ depth, waits }, at) => {
    while (above.length > 0 && rows[above.at(-1)!]!.depth >= depth) above.pop()
    if (above.length > 0) families[above.at(-1)!]!.children += 1
    if (waits) for (const parent of above) families[parent]!.needsYouBelow = true
    above.push(at)
  })
  let hiddenUnder: number | undefined
  return rows.map(({ depth, folded }, at) => {
    const family = families[at]!
    if (hiddenUnder !== undefined && depth > hiddenUnder) return { shows: false, family }
    hiddenUnder = folded && family.children > 0 ? depth : undefined
    return { shows: true, family }
  })
}
