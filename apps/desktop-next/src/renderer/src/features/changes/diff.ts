import type { FileDiff, Hunk } from '@shared/nexus-kit/protocol/types'
import type { PickedLine } from '@/models/workbench/comments'

// From files with hunks to the flat rows that the view draws.

export interface Line extends PickedLine {
  /** Its place among the file's lines, for picking. */
  at: number
  /** `\ No newline at end of file` follows it. */
  noBreak?: boolean
}

export interface ParsedHunk {
  header: string
  lines: Line[]
}

export function parseHunks(hunks: readonly Hunk[]): ParsedHunk[] {
  let at = 0
  return hunks.map((hunk) => {
    let old = hunk.oldStart
    let next = hunk.newStart
    const lines: Line[] = []
    for (const raw of hunk.lines) {
      const sign = raw[0]
      if (sign === '\\') {
        const last = lines[lines.length - 1]
        if (last) last.noBreak = true
        continue
      }
      const line: Line = { sign: sign === '+' || sign === '-' ? sign : ' ', text: raw.slice(1), at: at++ }
      if (line.sign !== '+') line.old = old++
      if (line.sign !== '-') line.new = next++
      lines.push(line)
    }
    const range = `@@ -${hunk.oldStart},${hunk.oldLines} +${hunk.newStart},${hunk.newLines} @@`
    return { header: hunk.heading ? `${range} ${hunk.heading}` : range, lines }
  })
}

/** Old on the left, new on the right: a run of removed lines sits beside the run of added ones after it. */
export function pairs(lines: readonly Line[]): [Line | undefined, Line | undefined][] {
  const rows: [Line | undefined, Line | undefined][] = []
  let removed: Line[] = []
  let added: Line[] = []
  const flush = () => {
    for (let i = 0; i < Math.max(removed.length, added.length); i++) rows.push([removed[i], added[i]])
    removed = []
    added = []
  }
  for (const line of lines) {
    if (line.sign === '-') {
      if (added.length) flush()
      removed.push(line)
    } else if (line.sign === '+') added.push(line)
    else {
      flush()
      rows.push([line, line])
    }
  }
  flush()
  return rows
}

export type Row =
  | { kind: 'file'; key: string; diff: FileDiff; folded: boolean }
  | { kind: 'note'; key: string; path: string; text: string }
  | { kind: 'hunk'; key: string; path: string; text: string }
  | { kind: 'line'; key: string; path: string; hunk: number; line: Line }
  | { kind: 'pair'; key: string; path: string; hunk: number; left?: Line; right?: Line }
  | { kind: 'box'; key: string; path: string }

export interface Options {
  split: boolean
  folded: Record<string, boolean>
  /** The comment box stands after this line. */
  box?: { path: string; after: number }
}

export function rowsOf(files: readonly FileDiff[], hunksOf: (diff: FileDiff) => ParsedHunk[], { split, folded, box }: Options): Row[] {
  const rows: Row[] = []
  for (const diff of files) {
    const { path, binary } = diff.file
    const shut = !!folded[path]
    rows.push({ kind: 'file', key: path, diff, folded: shut })
    if (shut) continue
    if (diff.tooLarge) rows.push({ kind: 'note', key: `${path}:n`, path, text: "This file's changes are too large to show." })
    else if (binary) rows.push({ kind: 'note', key: `${path}:n`, path, text: 'Binary file changed' })
    else if (diff.hunks.length === 0) rows.push({ kind: 'note', key: `${path}:n`, path, text: diff.file.status === 'renamed' ? 'Renamed, with the same content.' : 'No lines to show.' })
    hunksOf(diff).forEach((hunk, h) => {
      // A file that is all new or all gone needs no word on where its lines are, nor does the part it begins with.
      const { newStart, heading } = diff.hunks[h]!
      if (h > 0 || heading || (diff.file.status === 'modified' && newStart > 1) || (diff.file.status !== 'modified' && diff.hunks.length > 1)) rows.push({ kind: 'hunk', key: `${path}:h${h}`, path, text: hunk.header })
      const after = (lines: (Line | undefined)[]) => {
        if (box?.path === path && lines.some((line) => line?.at === box.after)) rows.push({ kind: 'box', key: `${path}:box`, path })
      }
      if (split)
        for (const [left, right] of pairs(hunk.lines)) {
          rows.push({ kind: 'pair', key: `${path}:${left?.at ?? ''}-${right?.at ?? ''}`, path, hunk: h, left, right })
          after([left, right])
        }
      else
        for (const line of hunk.lines) {
          rows.push({ kind: 'line', key: `${path}:${line.at}`, path, hunk: h, line })
          after([line])
        }
    })
  }
  return rows
}
