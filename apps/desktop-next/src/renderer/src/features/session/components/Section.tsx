import type { ReactNode } from 'react'
import { ChevronDown, ChevronRight } from 'lucide-react'
import { bySession, kept } from '@/models/kept'
import { Icon } from '@/ui'

/** The parts of the Agents pane that the person folded, by session. */
const folded = kept<readonly string[]>('agents-folded', { session: bySession })

const toggle = (session: string, id: string) => {
  const had = folded.getState()[session] ?? []
  const next = had.includes(id) ? had.filter((one) => one !== id) : [...had, id]
  folded.put(session, next.length ? next : undefined)
}

/**
 * A part of the Agents pane that folds: its name, how many it holds and what they do, and its own button. A folded one
 * keeps all of that, so stopping the commands or starting a side chat never needs it open.
 */
export function Section({ session, id, name, count, summary, action, children }: { session: string; id: string; name: string; count?: number; summary?: ReactNode; action?: ReactNode; children: ReactNode }) {
  const closed = folded((s) => !!s[session]?.includes(id))
  return (
    <section aria-label={name} className="flex flex-col">
      <div className="flex min-h-8 items-center gap-1">
        <h3 className="min-w-0 flex-1">
          <button type="button" aria-expanded={!closed} onClick={() => toggle(session, id)} className="focus-ring transition-state flex w-full min-w-0 items-center gap-2 rounded-md px-2 py-1.5 text-left hover:bg-hover">
            <Icon icon={closed ? ChevronRight : ChevronDown} size={14} className="shrink-0 text-icon" />
            <span className="shrink-0 text-xs font-medium text-foreground">{name}</span>
            {count !== undefined && <span className="shrink-0 rounded-full bg-muted px-1.5 text-xs text-muted-foreground tabular-nums">{count}</span>}
            {summary && <span className="flex min-w-0 items-center gap-1.5 truncate text-xs font-normal text-faint">{summary}</span>}
          </button>
        </h3>
        {action}
      </div>
      {!closed && <div className="flex flex-col gap-1 pt-1">{children}</div>}
    </section>
  )
}
