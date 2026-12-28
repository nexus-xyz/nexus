import { Copy, MessageSquareText, StickyNote, Trash2 } from 'lucide-react'
import { useStore } from 'zustand'
import { keyCaps } from '@/models/keys'
import { IconButton } from '@/ui'
import { Book, type Frame } from '../book'
import type { Notebook } from '../notebook'
import { boxesOf } from '../read/blocks'
import { runsOn } from '../read/text'
import { Hues } from './hues'

const bar = 'pointer-events-auto absolute z-10 flex h-9 w-max items-center gap-0.5 rounded-control bg-lid px-1.5 shadow-pop ring-1 ring-ring-menu animate-pop'
/** Under a line, or over it at the end of the view; whole within its page. */
function under(book: Book, frame: Frame, box: readonly number[], wide: number) {
  const top = box[3]! * frame.scale + 8
  const low = frame.top + top + 44 > book.host.scrollTop + book.host.clientHeight
  return { left: Math.max(Math.min(box[0]! * frame.scale, book.host.scrollLeft + book.host.clientWidth - frame.left - wide), book.host.scrollLeft - frame.left + 8), top: low ? box[1]! * frame.scale - 44 : top }
}

/** What a selection can become: a highlight in a colour, a note, a copy. */
export function SelectionBar({ notebook, frame, onCopy, onAsk }: { notebook: Notebook; frame: Frame; onCopy(): void; onAsk?(): void }) {
  const { book } = notebook
  const selection = useStore(book.store, (state) => (state.choosing ? undefined : state.selection))
  useStore(book.store, (state) => state.read)
  if (!selection) return null
  const [from, to] = Book.ends(selection, book.pageOf)
  const text = book.held(frame.page)
  // Where it ends, or the last page of it in view.
  const last = Math.min(to.page + 1, Math.max(...book.state.frames.map((one) => one.page)))
  const box = text && frame.page === last ? boxesOf(text.glyphs, runsOn(from, to, last - 1, book.pageOf(last - 1))).at(-1) : undefined
  if (!box) return null
  return (
    <div role="toolbar" aria-label="Selection" className={bar} style={under(book, frame, box, onAsk ? 280 : 210)} onMouseDown={(event) => event.preventDefault()}>
      <Hues label="Highlight" onPick={(hue) => void notebook.mark(selection, { hue })} />
      <span aria-hidden className="mx-1 h-4 w-px bg-border" />
      <IconButton icon={StickyNote} label="Add note" shortcut={keyCaps('N')} onClick={() => void notebook.mark(selection, { card: true })} />
      <IconButton icon={Copy} label="Copy with citation" onClick={onCopy} />
      {onAsk && <IconButton icon={MessageSquareText} label="Ask the agent" onClick={onAsk} />}
    </div>
  )
}

/** For the highlight that was pressed. */
export function PassageBar({ notebook, frame }: { notebook: Notebook; frame: Frame }) {
  const { selected, editing, notes } = useStore(notebook.store)
  const note = notes.find(({ id }) => id === selected)
  if (!note || editing || note.kind.kind !== 'passage' || notebook.placeOf(note)?.page !== frame.page) return null
  const box = notebook.linesOn(note.id, frame.page).at(-1)
  if (!box) return null
  return (
    <div role="toolbar" aria-label="Highlight" className={bar} style={under(notebook.book, frame, box, 210)} onMouseDown={(event) => event.preventDefault()}>
      <Hues value={[note.hue]} label="Color" onPick={(hue) => notebook.recolour(note.id, hue)} />
      <span aria-hidden className="mx-1 h-4 w-px bg-border" />
      <IconButton icon={StickyNote} label={note.card ? 'Edit note' : 'Add note'} onClick={() => notebook.edit(note.id)} />
      <IconButton icon={Trash2} label={note.card ? 'Delete note' : 'Delete highlight'} onClick={() => notebook.remove(note.id)} />
    </div>
  )
}
