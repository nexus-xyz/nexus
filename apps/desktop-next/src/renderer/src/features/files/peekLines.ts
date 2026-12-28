/** The most lines the card holds. The rest of a long file is a click away. */
const MOST = 600
/** Lines above the named one: it stands in the middle of the twelve that the card shows. */
const ABOVE = 5
const SHOWN = 12

export interface PeekLines {
  text: string
  /** The number of its first line. */
  first: number
  /** The named line, when the file still has it. */
  line?: number
  /** The line the card opens at. */
  top: number
}

/** The part of a file that the card shows, around the line that the answer names. Is that line gone, the file's end. */
export function peekLines(text: string, line?: number): PeekLines {
  const all = text.replace(/\r\n/g, '\n').replace(/\n$/, '').split('\n')
  const named = line && line <= all.length ? line : undefined
  const gone = !!line && !named
  const around = Math.min(line ?? 1, all.length)
  const first = around > MOST / 2 ? Math.max(1, Math.min(around - MOST / 2, all.length - MOST + 1)) : 1
  return { text: all.slice(first - 1, first - 1 + MOST).join('\n'), first, line: named, top: Math.max(first, gone ? all.length - SHOWN + 1 : (named ?? 1) - ABOVE) }
}
