import { HUES, type Hue } from '@shared/pdfNotes'
import { keyCaps } from '@/models/keys'
import { Tooltip } from '@/ui'
import { cn } from '@/lib/cn'
import { HUE_NAMES } from '../read/notesList'

export const FILL: Record<Hue, string> = { apricot: 'bg-note-apricot', ice: 'bg-note-ice', mint: 'bg-note-mint', iris: 'bg-note-iris', orchid: 'bg-note-orchid' }
/** A highlight lets the words through. */
export const TINT: Record<Hue, string> = { apricot: 'bg-note-apricot/40', ice: 'bg-note-ice/40', mint: 'bg-note-mint/40', iris: 'bg-note-iris/40', orchid: 'bg-note-orchid/40' }
export const noteColour = (hue: Hue) => ({ '--note': `var(--color-note-${hue})` }) as React.CSSProperties

/** The five colours. `value`: the ones that are on. */
export function Hues({ value = [], label, keys, onPick }: { keys?: boolean; value?: readonly Hue[]; label: string; onPick(hue: Hue): void }) {
  return (
    <span role="group" aria-label={label} className="flex items-center gap-0.5">
      {HUES.map((hue, n) => (
        <Tooltip key={hue} label={HUE_NAMES[hue]} shortcut={keys ? keyCaps(String(n + 1)) : undefined}>
          <button type="button" aria-label={HUE_NAMES[hue]} aria-pressed={value.includes(hue)} onClick={() => onPick(hue)} className={cn('transition-state press flex size-6 items-center justify-center rounded-full hover:bg-hover', value.includes(hue) && 'bg-selected ring-1 ring-grip')}>
            <span className={cn('size-3.5 rounded-full', FILL[hue])} />
          </button>
        </Tooltip>
      ))}
    </span>
  )
}
