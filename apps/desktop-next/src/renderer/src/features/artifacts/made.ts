import type { Picture, Row } from '@/models/sessions'
import { fileLinks } from '@/lib/fileLinks'
import { writtenPage } from '@/lib/writtenPage'

/** A page that the session made or changed. */
export interface Made {
  id: string
  title?: string
  /** The call that wrote it last: another one means a new version. */
  write: string
}

const read = new WeakMap<readonly Row[], readonly Made[]>()

/**
 * While a sub-agent writes, each draw makes a new array of the same rows (models/sessions/live.ts), so the caches by
 * array miss. A row keeps its object while it says the same, so what one row holds is kept per row.
 */
function perRow<T>(of: (row: Row) => T): (row: Row) => T {
  const kept = new WeakMap<Row, T>()
  return (row) => {
    if (kept.has(row)) return kept.get(row) as T
    const value = of(row)
    kept.set(row, value)
    return value
  }
}

const pageOf = perRow((row) => (row.kind === 'tool' ? writtenPage(row) : undefined))

/** The session's pages, the one written last first. A write that names no title keeps the one from before. */
export function madeIn(rows: readonly Row[]): readonly Made[] {
  const had = read.get(rows)
  if (had) return had
  const all = new Map<string, Made>()
  for (const row of rows) {
    const page = pageOf(row)
    if (!page) continue
    const title = page.title ?? all.get(page.id)?.title
    all.delete(page.id)
    all.set(page.id, { id: page.id, ...(title && { title }), write: row.key })
  }
  const made = [...all.values()].reverse()
  read.set(rows, made)
  return made
}

const seen = new WeakMap<readonly Row[], readonly Picture[]>()

/** The pictures of a row and of its children, oldest first. */
const picturesOf: (row: Row) => readonly Picture[] = perRow((row) => (row.kind === 'tool' ? [...(row.images ?? []).filter((one) => one.data), ...row.children.flatMap(picturesOf)] : []))

/** The pictures that the agent took or made in the session, the newest first. */
export function picturesIn(rows: readonly Row[]): readonly Picture[] {
  const had = seen.get(rows)
  if (had) return had
  const all = rows.flatMap(picturesOf).reverse()
  seen.set(rows, all)
  return all
}

/** Where an agent leaves what it made to look at. */
const MADE_FOR_YOU = /(?:^|\/)\.nexus\/artifacts\/.*\.(?:(png|jpe?g|gif|webp)|mp4|webm|mov)$/i

export interface Media {
  pictures: readonly string[]
  videos: readonly string[]
}
const linked = new WeakMap<readonly Row[], Media>()

/** The media that an answer links to, in its order: each path, and whether it is a picture. */
const mediaOf = perRow((row): readonly (readonly [string, boolean])[] => {
  if (row.kind !== 'text' || !row.text.includes('.nexus/artifacts/')) return []
  return fileLinks(row.text).flatMap(({ path }) => {
    const kind = MADE_FOR_YOU.exec(path)
    return kind ? [[path, !!kind[1]] as const] : []
  })
})

/** The pictures and videos that the answers link to, each once, the newest first. */
export function mediaIn(rows: readonly Row[]): Media {
  const had = linked.get(rows)
  if (had) return had
  const all = new Map<string, boolean>()
  for (const row of rows) {
    for (const [path, picture] of mediaOf(row)) {
      all.delete(path)
      all.set(path, picture)
    }
  }
  const newest = [...all].reverse()
  const media = { pictures: newest.filter(([, picture]) => picture).map(([path]) => path), videos: newest.filter(([, picture]) => !picture).map(([path]) => path) }
  linked.set(rows, media)
  return media
}

/** The version one step older or newer, or undefined at the end. The newest is 0: it stays the newest. */
export function step(shown: number, latest: number, by: -1 | 1): number | undefined {
  const next = shown + by
  return next < 1 || next > latest ? undefined : next === latest ? 0 : next
}
