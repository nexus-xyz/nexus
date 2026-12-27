import type { Row } from '@/models/sessions'
import { writtenPage } from '@/lib/writtenPage'
import { changedLines, fileOf } from './toolFile'

// What one turn made: the files its calls wrote, and the pages its commands published (GPUI answer_links.rs). It is read from the
// calls, so it is there with the answer, on every computer and after a restart. What a command wrote is not in it:
// Changes has the whole turn.

export interface WroteFile {
  path: string
  added: number
  removed: number
}
export interface TurnMade {
  files: readonly WroteFile[]
  pages: readonly { id: string; title?: string }[]
}

type End = Extract<Row, { kind: 'end' }>
const read = new WeakMap<Row, { first: Row | undefined; made: TurnMade }>()

/**
 * Each ended turn on the screen asks this on every change, so the answer is kept until its rows are others. While older
 * rows are not here (`whole` is false), a turn whose beginning is among them says nothing: its count would be too low.
 */
export function madeBy(rows: readonly Row[], key: string, whole = true): TurnMade | undefined {
  const at = rows.findLastIndex((row) => row.key === key)
  const end = rows[at] as End | undefined
  if (!end) return undefined
  const start = rows.findLastIndex((row, i) => i < at && row.kind === 'end') + 1
  if (start === 0 && !whole && rows[0]!.kind !== 'user') return undefined
  const had = read.get(end)
  if (had && had.first === rows[start]) return had.made
  const files = new Map<string, WroteFile>()
  const pages = new Map<string, { id: string; title?: string }>()
  const look = (row: Row) => {
    if (row.kind !== 'tool') return
    row.children.forEach(look)
    if (row.state !== 'done') return
    // A page tool's own row has its card. A command's row folds away with it.
    const page = row.name === 'Bash' ? writtenPage(row) : undefined
    if (page) pages.set(page.id, { id: page.id, title: page.title ?? pages.get(page.id)?.title })
    const path = row.name === 'Read' ? undefined : fileOf(row.name, row.input)?.path
    if (!path) return
    const { added, removed } = changedLines(row.name, row.input)
    const was = files.get(path)
    files.set(path, { path, added: (was?.added ?? 0) + added, removed: (was?.removed ?? 0) + removed })
  }
  rows.slice(start, at).forEach(look)
  const made = { files: [...files.values()], pages: [...pages.values()] }
  read.set(end, { first: rows[start], made })
  return made
}
