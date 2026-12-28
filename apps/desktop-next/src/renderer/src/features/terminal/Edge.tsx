import { useRef } from 'react'

/** The panel's top edge: dragged, or moved by the arrow keys. A double click puts the usual height back. */
export function Edge({ height, onResize, onSettle, onReset }: { height: number; onResize(height: number): void; onSettle(): void; onReset(): void }) {
  const start = useRef<{ y: number; height: number } | null>(null)
  return (
    <div
      role="separator"
      aria-orientation="horizontal"
      aria-label="Resize the terminal"
      aria-valuenow={height}
      tabIndex={0}
      className="group/edge no-drag absolute inset-x-0 -top-[3px] z-10 h-1.5 cursor-row-resize touch-none outline-none"
      onDoubleClick={onReset}
      onKeyDown={(e) => {
        const step = e.key === 'ArrowUp' ? 16 : e.key === 'ArrowDown' ? -16 : 0
        if (!step) return
        e.preventDefault()
        onResize(height + step)
      }}
      // A tab that comes under the pointer would else be dragged instead (Splitter).
      onMouseDown={(e) => e.preventDefault()}
      onPointerDown={(e) => {
        start.current = { y: e.clientY, height }
        e.currentTarget.setPointerCapture(e.pointerId)
        document.documentElement.dataset.resizing = ''
      }}
      onPointerMove={(e) => {
        // A press that does not move is no drag: it would keep a height nobody chose.
        if (start.current && e.clientY !== start.current.y) onResize(start.current.height + start.current.y - e.clientY)
      }}
      onLostPointerCapture={() => {
        start.current = null
        delete document.documentElement.dataset.resizing
        onSettle()
      }}
    >
      <span aria-hidden className="transition-state mt-0.5 block h-0.5 rounded-full bg-grip opacity-0 group-hover/edge:opacity-50 group-focus-visible/edge:opacity-100 group-active/edge:opacity-100" />
    </div>
  )
}
