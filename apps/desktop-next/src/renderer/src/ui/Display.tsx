import * as A from '@radix-ui/react-avatar'
import { type ReactNode, useState } from 'react'
import { cn } from '@/lib/cn'
import { initials } from '@/lib/format'
import { useOwnPicture } from './Picture'
import { Swap } from './Swap'

// Small display pieces: Avatar, Badge, Skeleton.

export function Avatar({ name, src, size = 24, square, className }: { name: string | null | undefined; src?: string | null; size?: number; square?: boolean; className?: string }) {
  const picture = useOwnPicture(src)
  // Photos fill their circle. Logos keep the whole image, even on a dark surface.
  const fit = square ? 'size-full bg-paper object-contain' : 'size-full object-cover'
  const [broken, setBroken] = useState<string>()
  // Already in the page, such as a photo this device keeps: it is there with the first frame, and no initials before it.
  const here = picture?.startsWith('data:') && picture !== broken ? picture : undefined
  return (
    <A.Root className={cn('inline-flex shrink-0 items-center justify-center overflow-hidden bg-muted select-none', square ? 'rounded-sm' : 'rounded-full', className)} style={{ width: size, height: size }}>
      {here ? <img src={here} alt="" draggable={false} onError={() => setBroken(here)} className={fit} /> : <>
      {picture && picture !== broken && <A.Image src={picture} alt="" className={fit} />}
      {/* Drawn by CSS: a drawing of the name, and no words that a button around it would have to say. */}
      <A.Fallback className="font-semibold text-secondary before:content-[attr(data-initials)]" style={{ fontSize: Math.max(9, Math.round(size * 0.38)) }} data-initials={initials(name)} />
      </>}
    </A.Root>
  )
}

export type BadgeTone = 'neutral' | 'info' | 'success' | 'warning' | 'danger'
const tones: Record<BadgeTone, string> = {
  neutral: 'bg-muted text-secondary',
  info: 'bg-info/12 text-info',
  success: 'bg-success/12 text-success',
  warning: 'bg-warning/14 text-warning',
  danger: 'bg-destructive/12 text-destructive',
}

/** A count or a short status word. Counts above 50 read "50+" (ui/rows.rs:376-394). */
export function Badge({ children, tone = 'neutral', className }: { children: ReactNode; tone?: BadgeTone; className?: string }) {
  const text = typeof children === 'number' && children > 50 ? '50+' : children
  return <span className={cn('inline-flex h-5 items-center rounded-full px-[7px] text-xs leading-none whitespace-nowrap tabular-nums', tones[tone], className)}>{typeof text === 'object' ? text : <Swap of={String(text)}>{text}</Swap>}</span>
}

/** Bars in the shape of what comes. They show only when it takes a moment (`--wait`), and keep its place from the start. */
export function Skeleton({ width = '100%', className }: { width?: number | string; className?: string }) {
  return <div className={cn('animate-wait h-2.5 animate-breathe rounded-xs bg-selected', className)} style={{ width }} />
}
