import { useRef } from 'react'
import { cn } from '@/lib/cn'

// A vertical drag handle that resizes the pane beside it: the one on its left, or on its right with `side="right"`. Double-click resets; arrow keys step, Home and End go to the ends.

export interface SplitterProps {
  value: number
  min: number
  max: number
  onChange(value: number): void
  onReset?(): void
  side?: 'left' | 'right'
  /** How far an arrow key moves it. */
  step?: number
  label?: string
  className?: string
}

export function Splitter({ value, min, max, onChange, onReset, side = 'left', step = 8, label = 'Drag to resize; double-click to reset', className }: SplitterProps) {
  const start = useRef<{ x: number; v: number } | null>(null)
  const sign = side === 'left' ? 1 : -1
  const clamp = (v: number) => Math.max(min, Math.min(max, v))
  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-valuenow={value}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-label={label}
      tabIndex={0}
      className={cn('group/split no-drag w-1.5 cursor-col-resize py-3 outline-none', className)}
      onDoubleClick={onReset}
      onKeyDown={(e) => {
        if (e.key === 'ArrowLeft') onChange(clamp(value - step * sign))
        if (e.key === 'ArrowRight') onChange(clamp(value + step * sign))
        if (e.key === 'Home') onChange(min)
        if (e.key === 'End') onChange(max)
      }}
      // What moves under the pointer, such as a row that can be dragged, would else start a drag of its own and end this one.
      onMouseDown={(e) => e.preventDefault()}
      onPointerDown={(e) => {
        start.current = { x: e.clientX, v: value }
        e.currentTarget.setPointerCapture(e.pointerId)
        // The pane follows the pointer, with no transition.
        document.documentElement.dataset.resizing = ''
      }}
      onPointerMove={(e) => {
        if (start.current) onChange(clamp(start.current.v + (e.clientX - start.current.x) * sign))
      }}
      onLostPointerCapture={() => {
        start.current = null
        delete document.documentElement.dataset.resizing
      }}
    >
      {/* It shows where to take hold: under the pointer, while it is dragged, and to the keyboard. */}
      <span aria-hidden className="transition-state mx-auto block h-full w-0.5 rounded-full bg-grip opacity-0 group-hover/split:opacity-50 group-focus-visible/split:opacity-100 group-active/split:opacity-100" />
    </div>
  )
}
