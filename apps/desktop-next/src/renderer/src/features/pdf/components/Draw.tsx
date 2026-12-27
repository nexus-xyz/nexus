import { Eraser, Pencil } from 'lucide-react'
import { useStore } from 'zustand'
import { keyCaps } from '@/models/keys'
import { Button, IconButton } from '@/ui'
import type { Frame } from '../book'
import type { Notebook } from '../notebook'
import { InkLines } from './InkLines'

/** What the pen is drawing now, on the page or on a card of it. */
export function LiveInk({ notebook, frame }: { notebook: Notebook; frame: Frame }) {
  const live = useStore(notebook.store, (state) => (state.stroke?.page === frame.page ? state.stroke : undefined))
  if (!live) return null
  const [x, y] = live.corner
  return (
    <div className="absolute" style={{ left: x * frame.scale, top: y * frame.scale }}>
      <InkLines ink={{ width: live.width, strokes: [live.points] }} scale={frame.scale} className={live.card ? 'stroke-note-ink' : 'stroke-page-ink'} />
    </div>
  )
}

/** While the pen or the eraser is in hand. */
export function DrawBar({ notebook }: { notebook: Notebook }) {
  const tool = useStore(notebook.store, (state) => state.tool)
  if (tool !== 'pen' && tool !== 'eraser') return null
  const take = (next: 'pen' | 'eraser') => () => tool !== next && notebook.take(next)
  return (
    <div role="toolbar" aria-label="Draw" onMouseDown={(event) => event.preventDefault()} className="absolute bottom-3 left-1/2 z-10 flex h-9 -translate-x-1/2 animate-arrive items-center gap-0.5 rounded-control bg-lid px-1.5 shadow-pop ring-1 ring-ring-menu">
      <IconButton icon={Pencil} label="Pen" shortcut={keyCaps('P')} active={tool === 'pen'} aria-pressed={tool === 'pen'} onClick={take('pen')} />
      <IconButton icon={Eraser} label="Eraser" shortcut={keyCaps('E')} active={tool === 'eraser'} aria-pressed={tool === 'eraser'} onClick={take('eraser')} />
      <Button size="sm" variant="ghost" onClick={() => notebook.take()}>
        Done
      </Button>
    </div>
  )
}
