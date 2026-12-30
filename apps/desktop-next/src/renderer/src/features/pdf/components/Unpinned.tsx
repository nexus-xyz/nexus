import { Pin, Plus, Trash2 } from 'lucide-react'
import { useStore } from 'zustand'
import { Button, IconButton, Popover, PopoverContent, PopoverTrigger } from '@/ui'
import type { Notebook } from '../notebook'
import { pageName } from '../read/labels'
import { CardText } from './Cards'
import { Hues, noteColour } from './hues'
import { InkLines } from './InkLines'

/** The notes that are on no page: those taken off one, which go back to where they were, and loose ones. */
export function Unpinned({ notebook, open, onOpenChange }: { notebook: Notebook; open: boolean; onOpenChange(open: boolean): void }) {
  const { notes, editing } = useStore(notebook.store)
  const labels = useStore(notebook.book.store, (state) => state.labels)
  const some = notes.filter((note) => note.lifted || note.kind.kind === 'desk')
  if (!some.length) return null
  return (
    <Popover open={open} onOpenChange={(next) => (next || notebook.stopEditing(), onOpenChange(next))}>
      <PopoverTrigger asChild>
        <Button size="sm" className="absolute right-3 bottom-3 z-10 bg-menu shadow-pop">
          Unpinned notes
          <span className="text-muted-foreground tabular-nums">{some.length}</span>
        </Button>
      </PopoverTrigger>
      <PopoverContent side="top" align="end" className="max-h-112 w-72 overflow-auto p-2">
        <div className="flex flex-col gap-2">
          {some.map((note) => {
            const page = note.lifted && notebook.placeOf(note)?.page
            return (
              <div key={note.id} role="note" aria-label={page ? `Note of page ${pageName(labels, page)}` : 'Note'} className="flex flex-col rounded-control bg-surface shadow-panel">
                <div className="relative h-24 overflow-hidden rounded-t-control text-sm text-note-ink" style={{ ...noteColour(note.hue), backgroundColor: 'var(--note)' }}>
                  {editing === note.id ? (
                    <CardText notebook={notebook} note={note} />
                  ) : (
                    <button
                      type="button"
                      aria-label={note.card?.text.trim() ? undefined : 'Edit note'}
                      className="block size-full overflow-auto text-left outline-none focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-inset"
                      onClick={() => notebook.edit(note.id)}
                    >
                      <span className="block min-h-full p-2 break-words whitespace-pre-wrap">{note.card?.text}</span>
                    </button>
                  )}
                  {note.card && <InkLines ink={note.card.ink} scale={1} className="stroke-note-ink" />}
                </div>
                <div className="flex items-center gap-0.5 p-1">
                  <Hues value={[note.hue]} label="Color" onPick={(hue) => notebook.recolour(note.id, hue)} />
                  <span className="flex-1" />
                  {page && <IconButton size="sm" icon={Pin} label={`Pin to page ${pageName(labels, page)}`} onClick={() => (notebook.stopEditing(), notebook.lift(note.id))} />}
                  <IconButton size="sm" icon={Trash2} label="Delete note" onClick={() => notebook.remove(note.id)} />
                </div>
              </div>
            )
          })}
          <Button size="sm" variant="ghost" icon={Plus} onClick={() => notebook.loose()}>
            New note
          </Button>
        </div>
      </PopoverContent>
    </Popover>
  )
}
