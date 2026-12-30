import type { Row } from '@/models/sessions'
import { splitSent } from './sent'

// How tall a row will be, from its words. The transcript needs it for every row that was not on the screen yet: the
// nearer the guess, the less the list moves when the row comes in, and the truer its scroll bar. The numbers are those
// of ui/prose.css; a real page checks them (`npm run long heights`).

/** Of a letter, in px. */
const LETTER = 6.7

const linesOf = (text: string, room: number) => Math.max(1, Math.ceil((text.length * LETTER) / Math.max(room, 80)))

/** An answer's blocks: words, lists, headings, code and tables. */
export function proseHeight(text: string, width: number): number {
  let height = 0
  /** The code block that is open: its fence. */
  let fence = ''
  /** What the line before was, for the room between two. */
  let was: 'none' | 'gap' | 'words' | 'list' | 'table' | 'code' = 'none'
  const room = (more = 12) => (height > 0 ? more : 0)
  for (const line of text.split('\n')) {
    const mark = /^\s*(`{3,}|~{3,})/.exec(line)?.[1]
    if (fence) {
      if (mark?.startsWith(fence) && line.trim() === mark) fence = ''
      else height += 20
      continue
    }
    if (mark) {
      height += room() + 22
      fence = mark
      was = 'code'
      continue
    }
    if (!line.trim()) {
      // A list goes on after an empty line.
      if (was !== 'list' && was !== 'none') was = 'gap'
      continue
    }
    const heading = /^(#{1,6})\s/.exec(line)
    if (heading) {
      const level = heading[1]!.length
      height += room(level < 3 ? 24 : 20) + (level === 1 ? 28 : level === 2 ? 24 : level < 5 ? 22 : 20) - 8
      was = 'gap'
    } else if (/^\s*([-*+]|\d+[.)])\s/.test(line)) {
      const deep = /^\s*/.exec(line)![0].length * 11
      height += (was === 'list' ? 4 : room()) + 22 * linesOf(line.trim(), width - 24 - deep)
      was = 'list'
    } else if (/^\s*\|/.test(line)) {
      if (/^[\s|:-]+$/.test(line)) continue
      height += (was === 'table' ? 0 : room()) + 33
      was = 'table'
    } else {
      // Lines of one paragraph run on.
      height += was === 'words' ? 22 * ((line.length * LETTER) / width) : room() + 22 * linesOf(line, width)
      was = 'words'
    }
  }
  return Math.max(22, Math.round(height))
}

/** Words as they were typed: each line is one. */
function typedHeight(text: string, width: number, line: number): number {
  return text.split('\n').reduce((sum, one) => sum + line * linesOf(one, width), 0)
}

const known = new WeakMap<Row, { width: number; height: number }>()

/** The height of `row` in a column of `width` px, without the gap above it. */
export function heightOf(row: Row, width: number): number {
  const had = known.get(row)
  if (had?.width === width) return had.height
  const height = guess(row, width)
  known.set(row, { width, height })
  return height
}

function guess(row: Row, width: number): number {
  switch (row.kind) {
    case 'text':
      return proseHeight(row.text, width)
    case 'user': {
      if (row.from) return 28
      const { text, files } = splitSent(row.text)
      const long = text.length > 1500 || text.split('\n', 17).length > 16
      const words = typedHeight(text, width * 0.8 - 28, 22) + 16
      // Its buttons are under it, and its files over it.
      return (text ? (long ? Math.min(words, 320) + 32 : words) : 0) + 24 + (files.length || row.images.length ? 72 : 0)
    }
    case 'call':
      return 130
    // Most of its cards are one line; a write that waits or a session has two.
    case 'nexus':
      return 42
    case 'note':
      // A silent command is a step; one the agent was not told of says so under it.
      if (row.silent) return 44 + (row.silent.delivered ? 0 : 22)
      return row.tone === 'error' ? 14 + typedHeight(row.text, width - 60, 18) : 16
    default:
      return 28
  }
}

