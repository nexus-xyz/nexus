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

/** The session's pages, the one written last first. A write that names no title keeps the one from before. */
export function madeIn(rows: readonly Row[]): readonly Made[] {
  const had = read.get(rows)
  if (had) return had
  const all = new Map<string, Made>()
  for (const row of rows) {
    const page = row.kind === 'tool' ? writtenPage(row) : undefined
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

/** The pictures that the agent took or made in the session, the newest first. */
export function picturesIn(rows: readonly Row[]): readonly Picture[] {
  const had = seen.get(rows)
  if (had) return had
  const of = (row: Row): Picture[] => (row.kind === 'tool' ? [...(row.images ?? []).filter((one) => one.data), ...row.children.flatMap(of)] : [])
  const all = rows.flatMap(of).reverse()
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

/** The pictures and videos that the answers link to, each once, the newest first. */
export function mediaIn(rows: readonly Row[]): Media {
  const had = linked.get(rows)
  if (had) return had
  const all = new Map<string, boolean>()
  for (const row of rows) {
    if (row.kind !== 'text' || !row.text.includes('.nexus/artifacts/')) continue
    for (const { path } of fileLinks(row.text)) {
      const kind = MADE_FOR_YOU.exec(path)
      if (!kind) continue
      all.delete(path)
      all.set(path, !!kind[1])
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
