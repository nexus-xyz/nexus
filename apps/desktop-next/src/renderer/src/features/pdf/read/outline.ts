// The contents of a PDF, from its own outline (nexus #2533).

export interface Spot {
  /** The file's page, from 1. */
  page: number
  /** How far down it, as a share of its height. */
  down: number
}
export interface Entry {
  title: string
  depth: number
  to?: Spot
  open: boolean
  /** The index past its last descendant. */
  end: number
}
/** An item as pdf.js gives it. */
export interface Item {
  title: string
  dest: unknown
  count?: number
  items: Item[]
}

const MOST = 10_000
const DEEPEST = 24
/** A jump lands on its line within a rounding. */
const SLACK = 0.002

export async function readOutline(items: readonly Item[] | null, goesTo: (dest: unknown) => Promise<Spot | undefined>): Promise<Entry[]> {
  const entries: (Entry & { dest: unknown })[] = []
  const walk = (some: readonly Item[], depth: number) => {
    if (depth >= DEEPEST) return
    for (const item of some) {
      if (entries.length >= MOST) return
      // eslint-disable-next-line no-control-regex
      const title = typeof item.title === 'string' ? item.title.slice(0, 1024).split(/[\s\u0000-\u001f\u007f]+/).filter(Boolean).join(' ') : ''
      if (!title) continue
      const entry = { title, depth, open: (item.count ?? 0) > 0, end: 0, dest: item.dest }
      entries.push(entry)
      walk(item.items ?? [], depth + 1)
      entry.end = entries.length
    }
  }
  walk(items ?? [], 0)
  return Promise.all(entries.map(async ({ dest, ...entry }) => ({ ...entry, to: dest ? await goesTo(dest).catch(() => undefined) : undefined })))
}

/** The section at `at`: the last one that starts there or above, the deepest of those that start on one line. */
export function sectionAt(entries: readonly Entry[], at: Spot): number {
  let best = -1
  entries.forEach(({ to }, n) => {
    if (!to || to.page > at.page || (to.page === at.page && to.down > at.down + SLACK)) return
    const seen = entries[best]?.to
    if (!seen || to.page > seen.page || (to.page === seen.page && to.down >= seen.down)) best = n
  })
  return best
}

export interface Row {
  entry: number
  /** For one with others under it: whether they show. */
  open?: boolean
  hit?: readonly [number, number]
}

function hitIn(title: string, words: string): Row['hit'] {
  const wanted = words.toLowerCase()
  for (let from = 0; from < title.length; from++) {
    // Lower case may be longer than what it is of.
    for (let to = from + 1, low = ''; to <= title.length; to++) {
      low += title[to - 1]!.toLowerCase()
      if (!wanted.startsWith(low.slice(0, wanted.length))) break
      if (low.length >= wanted.length) return [from, to]
    }
  }
}

/** The rows to show: those whose parents are open, or with `words` the ones that hold them, under their parents. */
export function outlineRows(entries: readonly Entry[], open: ReadonlyMap<number, boolean>, words: string): Row[] {
  const wanted = words.trim()
  const rows: Row[] = []
  if (!wanted) {
    for (let n = 0; n < entries.length; ) {
      const entry = entries[n]!
      const parent = entry.end > n + 1
      const shows = parent && (open.get(n) ?? entry.open)
      rows.push({ entry: n, open: parent ? shows : undefined })
      n = parent && !shows ? entry.end : n + 1
    }
    return rows
  }
  const hits = entries.map((entry) => hitIn(entry.title, wanted))
  const kept = new Set<number>()
  const parents: number[] = []
  entries.forEach((entry, n) => {
    while (parents.length && entries[parents.at(-1)!]!.end <= n) parents.pop()
    if (hits[n]) for (const one of [...parents, n]) kept.add(one)
    if (entry.end > n + 1) parents.push(n)
  })
  return [...kept]
    .sort((a, b) => a - b)
    .map((n) => ({ entry: n, open: entries[n]!.end > n + 1 ? kept.has(n + 1) || [...kept].some((one) => one > n && one < entries[n]!.end) : undefined, hit: hits[n] }))
}

/** The row that stands for `entry`: its own, or its nearest parent's when it is folded away. */
export const rowOf = (entries: readonly Entry[], rows: readonly Row[], entry: number) => rows.findLastIndex((row) => row.entry <= entry && entries[row.entry]!.end > entry)
