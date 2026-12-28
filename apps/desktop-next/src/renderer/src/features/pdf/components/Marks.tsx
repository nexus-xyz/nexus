import { useMemo } from 'react'
import { useStore } from 'zustand'
import { cn } from '@/lib/cn'
import { Book, type Frame } from '../book'
import { boxesOf, spanBoxes } from '../read/blocks'
import { onPage } from '../read/find'
import type { Notebook } from '../notebook'
import type { Box } from '../read/glyphs'
import { Cards } from './Cards'
import { noteColour, TINT } from './hues'
import { LiveInk } from './Draw'
import { InkLines } from './InkLines'
import { PassageBar, SelectionBar } from './NoteBars'

/** Boxes in points, on a page of `scale` pixels a point. */
export const boxAt = ([left, top, right, bottom]: Box, scale: number) => ({ left: left * scale, top: top * scale, width: (right - left) * scale, height: (bottom - top) * scale })

const Tint = ({ boxes, scale, className }: { boxes: readonly Box[]; scale: number; className: string }) => boxes.map((box, n) => <span key={n} className={`absolute ${className}`} style={boxAt(box, scale)} />)

/** What lies on a page in view: the highlights, the matches of find, and the selection. It takes no press. */
function PageMarks({ notebook, frame }: { notebook: Notebook; frame: Frame }) {
  const { book } = notebook
  const { page, scale } = frame
  const text = useStore(book.store, (state) => (state.read, book.held(page)))
  const matches = useStore(book.store, (state) => state.matches)
  const selection = useStore(book.store, (state) => state.selection)
  const found = useMemo(() => {
    if (!matches || !text) return
    const boxes: [Box[], Box[]] = [[], []]
    const { from, hits } = onPage(matches, page - 1)
    const blocks = book.blocksOf(text)
    hits.forEach((hit, n) => boxes[from + n === matches.current ? 1 : 0].push(...spanBoxes(text.glyphs, blocks, hit.first, hit.last)))
    return boxes
  }, [matches, text, page, book])
  const read = useStore(book.store, (state) => state.selection && state.read)
  const chosen = useMemo(() => {
    if (!selection || !text || read === undefined) return
    const [from, to] = Book.ends(selection, book.pageOf)
    return boxesOf(text.glyphs, book.selectionRuns(from, to, page - 1))
  }, [selection, text, page, book, read])
  return (
    <div aria-hidden className="absolute overflow-hidden" style={{ left: frame.left, top: frame.top, width: frame.width, height: frame.height }}>
      <Highlights notebook={notebook} frame={frame} />
      {found && <Tint boxes={found[0]} scale={scale} className="rounded-xs bg-page-match" />}
      {found && <Tint boxes={found[1]} scale={scale} className="rounded-xs bg-page-current" />}
      <Flashed book={book} frame={frame} />
      {chosen && <Tint boxes={chosen} scale={scale} className="bg-page-selection" />}
    </div>
  )
}

/** The quote that an answer led to: its lines, or a frame round what is nearest when the words are not all there. */
function Flashed({ book, frame: { page, scale, width, height } }: { book: Book; frame: Frame }) {
  const flash = useStore(book.store, (state) => (state.flash?.page === page ? state.flash : undefined))
  const text = useStore(book.store, (state) => (state.read, book.held(page)))
  if (!flash) return null
  const lines = flash.span && text ? spanBoxes(text.glyphs, book.blocksOf(text), ...flash.span) : []
  if (flash.sure) return lines.map((box, n) => <span key={`${flash.n} ${n}`} data-flash className="absolute animate-fade rounded-xs bg-page-current" style={boxAt(box, scale)} />)
  const [left, top, right, bottom] = lines.length ? lines.reduce(([l, t, r, b], box) => [Math.min(l, box[0]), Math.min(t, box[1]), Math.max(r, box[2]), Math.max(b, box[3])]) : [0, 0, width / scale, height / scale]
  return <span key={flash.n} data-flash className="absolute animate-fade rounded-xs border-2 border-page-current" style={boxAt([left, top, right, bottom], scale)} />
}

/** Marked passages, underlined when they have a note, and what was drawn. */
function Highlights({ notebook, frame: { page, scale } }: { notebook: Notebook; frame: Frame }) {
  const { notes, places, selected } = useStore(notebook.store)
  useStore(notebook.book.store, (state) => state.read)
  return notes.map((note) => {
    if (note.kind.kind === 'ink') return note.kind.page === page && <InkLines key={note.id} ink={note.kind.ink} scale={scale} className="stroke-page-ink" />
    if (!places.get(note.id)?.some((part) => part.page === page)) return null
    return notebook.linesOn(note.id, page).map((box, n) => (
      <span key={`${note.id} ${n}`} className={cn('absolute rounded-xs', TINT[note.hue], (note.card || note.id === selected) && 'border-b-2 border-(--note)', note.id === selected && 'ring-1 ring-(--note)')} style={{ ...boxAt(box, scale), ...noteColour(note.hue) }} />
    ))
  })
}

export function Marks({ notebook, onCopy, onAsk }: { notebook: Notebook; onCopy(): void; onAsk?(): void }) {
  const frames = useStore(notebook.book.store, (state) => state.frames)
  return (
    <div data-pdf-marks className="pointer-events-none absolute top-0 left-0">
      {frames.map((frame) => (
        <PageMarks key={frame.page} notebook={notebook} frame={frame} />
      ))}
      {frames.map((frame) => (
        <div key={frame.page} className="absolute" style={{ left: frame.left, top: frame.top, width: frame.width, height: frame.height }}>
          <Cards notebook={notebook} frame={frame} />
          <LiveInk notebook={notebook} frame={frame} />
        </div>
      ))}
      {frames.map((frame) => (
        <div key={frame.page} className="absolute" style={{ left: frame.left, top: frame.top }}>
          <PassageBar notebook={notebook} frame={frame} />
          <SelectionBar notebook={notebook} frame={frame} onCopy={onCopy} onAsk={onAsk} />
        </div>
      ))}
    </div>
  )
}
