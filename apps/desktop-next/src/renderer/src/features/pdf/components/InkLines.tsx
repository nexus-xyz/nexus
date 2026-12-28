import { memo } from 'react'
import type { Ink } from '@shared/pdfNotes'
import { cn } from '@/lib/cn'
import { pathOf } from '../read/ink'

/** Strokes of a pen, in points. */
export const InkLines = memo(function InkLines({ ink, scale, className }: { ink: Ink; scale: number; className?: string }) {
  if (!ink.strokes.length) return null
  return (
    <svg aria-hidden className={cn('pointer-events-none absolute inset-0 size-full overflow-visible fill-none', className)} strokeWidth={ink.width} strokeLinecap="round" strokeLinejoin="round">
      <g transform={`scale(${scale})`}>
        <path d={ink.strokes.map(pathOf).join('')} />
      </g>
    </svg>
  )
})
