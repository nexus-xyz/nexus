import { useMemo, useRef } from 'react'
import { useStore } from 'zustand'
import { HoverCard } from '@/ui'
import type { Notebook } from '../notebook'
import { FLAG, flags } from '../read/flags'
import { pageName } from '../read/labels'
import { lineOf } from '../read/notesList'
import { FILL } from './hues'

/** Small tabs at the edges for the notes on other pages. The list of notes is the way there by keyboard. */
export function Flags({ notebook, height }: { notebook: Notebook; height: number }) {
  const { book } = notebook
  const { notes, lost, places } = useStore(notebook.store)
  const labels = useStore(book.store, (state) => state.labels)
  // Which pages are in view, as words: the frames change with each scroll.
  const last = useRef('')
  // While they fly by the tabs stay as they are.
  const shown = useStore(book.store, (state) => (book.flying && last.current ? last.current : (last.current = state.frames.map(({ page }) => page).join(' '))))
  const all = useMemo(() => {
    const pages = shown.split(' ').filter(Boolean).map(Number)
    const [frame] = book.state.frames
    const usual = frame ? frame.height / frame.scale : 800
    return flags(notes.filter(({ id }) => !lost.has(id)).map((note) => (places.has(note.id) && note.kind.kind === 'passage' ? { ...note, kind: { ...note.kind, at: notebook.placeOf(note)! } } : note)), pages, height, (page) => book.held(page)?.height ?? usual)
  }, [notes, lost, places, shown, height, book, notebook])
  return all.map(({ side, top, notes: some }) => {
    const [first] = some
    const page = (id: string) => pageName(labels, notebook.placeOf(notes.find((note) => note.id === id)!)?.page ?? 1)
    return (
      <div key={first!.id} className={`absolute z-10 ${side === 'left' ? 'left-0' : 'right-0'}`} style={{ top }}>
        <HoverCard
          card={() => (
            <div className="flex max-h-72 w-70 flex-col gap-2 overflow-auto p-3 text-sm">
              {some.slice(0, 20).map((note) => (
                <div key={note.id} className="flex gap-2">
                  <span aria-hidden className={`mt-1.5 size-2 shrink-0 rounded-full ${FILL[note.hue]}`} />
                  <span className="min-w-0">
                    <span className="line-clamp-3 break-words">{lineOf(note).quoted ? `“${lineOf(note).text}”` : lineOf(note).text}</span>
                    <span className="text-xs text-muted-foreground">Page {page(note.id)}</span>
                  </span>
                </div>
              ))}
            </div>
          )}
        >
          <button
            type="button"
            tabIndex={-1}
            aria-label={`${some.length > 1 ? `${some.length} notes, from page` : 'Note on page'} ${page(first!.id)}`}
            onClick={() => notebook.goTo(notes.find((note) => note.id === first!.id)!)}
            className={`press flex items-center justify-center font-hint text-xs text-note-ink shadow-sm ${side === 'left' ? 'rounded-r-xs' : 'rounded-l-xs'} ${FILL[first!.hue]}`}
            style={FLAG}
          >
            <span className="max-w-full truncate px-0.5">{some.length > 1 ? `${some.length}×` : page(first!.id)}</span>
          </button>
        </HoverCard>
      </div>
    )
  })
}
