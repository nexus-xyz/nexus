import { type PointerEvent, useEffect, useRef, useState } from 'react'
import { PinOff, Trash2 } from 'lucide-react'
import { MOST_TEXT, type Note, type Pair } from '@shared/pdfNotes'
import { useStore } from 'zustand'
import { cn } from '@/lib/cn'
import { keyCaps } from '@/models/keys'
import { ContextMenu, ContextMenuItem, IconButton } from '@/ui'
import type { Frame } from '../book'
import type { Notebook } from '../notebook'
import { pageName } from '../read/labels'
import { InkLines } from './InkLines'
import { Hues, noteColour } from './hues'

/** Points, as the page has them: a card grows with it. */
const TYPE = 11
const LEAST: Pair = [48, 28]

/** The cards of a page in view. */
export function Cards({ notebook, frame }: { notebook: Notebook; frame: Frame }) {
  const notes = useStore(notebook.store, (state) => state.notes)
  useStore(notebook.store, (state) => state.places)
  useStore(notebook.book.store, (state) => state.read)
  return notes.map((note) => {
    if (!note.card) return null
    const at = notebook.cornerOf(note)
    return at?.page === frame.page && <CardOn key={note.id} notebook={notebook} note={note} at={[at.x, at.y]} frame={frame} />
  })
}

function CardOn({ notebook, note, at, frame }: { notebook: Notebook; note: Note; at: Pair; frame: Frame }) {
  const { scale } = frame
  const editing = useStore(notebook.store, (state) => state.editing === note.id)
  const selected = useStore(notebook.store, (state) => state.selected === note.id)
  const pen = useStore(notebook.store, (state) => state.tool === 'pen' || state.tool === 'eraser')
  const labels = useStore(notebook.book.store, (state) => state.labels)
  const { host } = notebook.book
  const card = note.card!
  /** While it is dragged. */
  const [drag, setDrag] = useState<{ x: number; y: number; how: 'move' | 'size'; by: Pair }>()
  const by: Pair = drag && Math.hypot(...drag.by) > 3 ? [drag.by[0] / scale, drag.by[1] / scale] : [0, 0]
  const room: Pair = [frame.width / scale, frame.height / scale]
  const corner: Pair = drag?.how === 'move' ? [clamp(at[0] + by[0], 0, room[0] - 12), clamp(at[1] + by[1], 0, room[1] - 12)] : at
  const size: Pair = drag?.how === 'size' ? [Math.max(card.size[0] + by[0], LEAST[0]), Math.max(card.size[1] + by[1], LEAST[1])] : card.size
  const box = { left: corner[0] * scale, top: corner[1] * scale, width: size[0] * scale, height: size[1] * scale }

  const dragging = !!drag
  useEffect(() => {
    if (!dragging) return
    const stop = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      event.stopPropagation()
      setDrag(undefined)
    }
    window.addEventListener('keydown', stop, true)
    return () => window.removeEventListener('keydown', stop, true)
  }, [dragging])
  const take = (how: 'move' | 'size') => (event: PointerEvent) => {
    event.stopPropagation()
    if (event.button !== 0 || (how === 'move' && editing)) return
    event.currentTarget.setPointerCapture(event.pointerId)
    setDrag({ x: event.clientX, y: event.clientY, how, by: [0, 0] })
  }
  const follow = (event: PointerEvent) => drag && setDrag({ ...drag, by: [event.clientX - drag.x, event.clientY - drag.y] })
  const drop = () => {
    if (!drag) return
    if (by[0] || by[1]) {
      if (drag.how === 'move') notebook.move(note.id, corner)
      else notebook.resize(note.id, size)
    } else if (drag.how === 'move') notebook.edit(note.id)
    setDrag(undefined)
  }

  if (note.lifted) return <div aria-hidden className="absolute rounded-sm border border-dashed" style={{ ...box, ...noteColour(note.hue), borderColor: 'var(--note)' }} />
  return (
    <>
      {editing && <CardTools notebook={notebook} note={note} style={{ left: Math.max(Math.min(box.left, host.scrollLeft + host.clientWidth - frame.left - 212), 0), top: box.top > 44 ? box.top - 40 : box.top + box.height + 6 }} />}
      <ContextMenu
        content={
          <>
            <ContextMenuItem keys={keyCaps('Enter')} movesFocus onSelect={() => notebook.edit(note.id)}>
              Edit note
            </ContextMenuItem>
            <ContextMenuItem keys={keyCaps('L')} onSelect={() => notebook.lift(note.id)}>
              Unpin from page
            </ContextMenuItem>
            <ContextMenuItem destructive keys={keyCaps('Backspace')} onSelect={() => notebook.remove(note.id)}>
              Delete note
            </ContextMenuItem>
          </>
        }
      >
        <div
          role="note"
          aria-label={`Note, page ${pageName(labels, frame.page)}`}
          data-note={note.id}
          data-rest={editing || drag ? undefined : ''}
          onPointerDown={take('move')}
          onPointerMove={follow}
          onPointerUp={drop}
          onPointerCancel={() => setDrag(undefined)}
          className={cn('pdf-card absolute overflow-hidden rounded-xs text-note-ink shadow-pop select-none', pen ? 'pointer-events-none' : 'pointer-events-auto', (selected || editing) && 'ring-2 ring-grip', drag?.how === 'move' ? 'cursor-grabbing' : 'cursor-default')}
          style={{ ...box, ...noteColour(note.hue), fontSize: TYPE * scale, lineHeight: 1.35 }}
        >
          {editing ? <CardText notebook={notebook} note={note} scale={scale} /> : <p className="h-full overflow-hidden break-words whitespace-pre-wrap" style={{ padding: 7 * scale }}>{card.text}</p>}
          <InkLines ink={card.ink} scale={scale} className="stroke-note-ink" />
          <span aria-hidden onPointerDown={take('size')} className="absolute right-0 bottom-0 size-3 cursor-nwse-resize" />
        </div>
      </ContextMenu>
    </>
  )
}
const clamp = (value: number, least: number, most: number) => Math.min(Math.max(value, least), Math.max(most, least))

/** The words of a card. They are kept as they are typed. */
export function CardText({ notebook, note, scale = 1, label = 'Note' }: { notebook: Notebook; note: Note; scale?: number; label?: string }) {
  const field = useRef<HTMLTextAreaElement>(null)
  useEffect(() => {
    field.current?.focus({ preventScroll: true })
    field.current?.setSelectionRange(field.current.value.length, field.current.value.length)
  }, [])
  return (
    <textarea
      ref={field}
      aria-label={label}
      placeholder="Write a note"
      maxLength={MOST_TEXT}
      value={note.card?.text ?? ''}
      onChange={(event) => notebook.type(note.id, event.target.value)}
      onPointerDown={(event) => event.stopPropagation()}
      onKeyDown={(event) => {
        // Every other key is the card's own.
        if (event.key !== 'Escape' && !(event.key === 'Enter' && (event.metaKey || event.ctrlKey))) return void (event.altKey || event.ctrlKey || event.metaKey || event.stopPropagation())
        event.preventDefault()
        event.stopPropagation()
        notebook.stopEditing()
        notebook.book.host.focus({ preventScroll: true })
      }}
      className="selectable block size-full resize-none bg-transparent text-note-ink outline-none placeholder:text-note-ink/60"
      style={{ padding: 7 * scale }}
    />
  )
}

function CardTools({ notebook, note, style }: { notebook: Notebook; note: Note; style: { left: number; top: number } }) {
  return (
    <div role="toolbar" aria-label="Note" onMouseDown={(event) => event.preventDefault()} className="pointer-events-auto absolute z-10 flex h-8 w-max items-center gap-0.5 rounded-control bg-lid px-1 shadow-pop ring-1 ring-ring-menu" style={style}>
      <Hues value={[note.hue]} label="Color" onPick={(hue) => notebook.recolour(note.id, hue)} />
      <IconButton size="sm" icon={PinOff} label="Unpin from page" onClick={() => (notebook.stopEditing(), notebook.lift(note.id))} />
      <IconButton size="sm" icon={Trash2} label="Delete note" onClick={() => notebook.remove(note.id)} />
    </div>
  )
}
