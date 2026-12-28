import { Check } from 'lucide-react'
import { clock, duration } from '@/lib/format'
import { useTick } from '@/lib/useTick'
import { now } from '@/services/core'
import { Icon } from '@/ui'
import type { Line } from './words'

/** Its own part: only it draws again each second. Nothing for a screen reader, which would say each one. */
export function Elapsed({ since }: { since: number }) {
  useTick(1_000)
  return (
    <span aria-hidden className="shrink-0 pr-1.5 text-xs text-faint tabular-nums">
      {clock(now() - since)}
    </span>
  )
}

/** The steps that are behind it, and how long each took. */
export const Done = ({ of: { done } }: { of: Line }) =>
  !done?.length ? null : (
    <span className="mt-0.5 flex flex-wrap gap-x-3 text-xs text-faint">
      {done.map(({ text, took }) => (
        <span key={text} className="flex items-center gap-1">
          <Icon icon={Check} size={12} /> {text} <span className="tabular-nums">{duration(took)}</span>
        </span>
      ))}
    </span>
  )
