import type { Note } from '@shared/pdfNotes'
import { pointOf } from './notesList'

// The flags at the edges of the view: one for each note on a page out of sight, on the left for those behind and on the
// right for those ahead, at the height that the note has on its page (nexus #2815).

export const FLAG = { width: 28, height: 24 }
const APART = FLAG.height + 2

export interface Flag {
  side: 'left' | 'right'
  /** Pixels from the top of the view. */
  top: number
  notes: Note[]
}

/** Each at its height; one that is too close goes down by up to its own height, else it joins the one above. */
export function flags(notes: readonly Note[], shown: readonly number[], height: number, pageHeight: (page: number) => number): Flag[] {
  if (!shown.length) return []
  const [first, last] = [Math.min(...shown), Math.max(...shown)]
  const side = (which: Flag['side']) => {
    const room = Math.max(height - FLAG.height, 0)
    const wanted = notes.flatMap((note) => {
      const at = pointOf(note)
      if (!at || note.lifted || (which === 'left' ? at.page >= first : at.page <= last)) return []
      return [{ note, top: Math.min(Math.max((at.y / pageHeight(at.page)) * height, 0), room) }]
    })
    const out: Flag[] = []
    for (const { note, top } of wanted.sort((a, b) => a.top - b.top)) {
      const above = out.at(-1)
      const free = above ? above.top + APART : 0
      const at = Math.max(top, free)
      if (above && (at - top > FLAG.height || at > room)) above.notes.push(note)
      else out.push({ side: which, top: at, notes: [note] })
    }
    return out
  }
  return [...side('left'), ...side('right')]
}
