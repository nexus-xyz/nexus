import type { Row } from '@/models/sessions'
import { timeOfDay } from '@/lib/format'
import { Chevron, Collapse } from '@/ui'
import { setFold, useOpened } from '../foldState'

/** What stays of a voice call: what was asked in it, how long it was, and all of its words, folded. */
export function CallCard({ row, session }: { row: Extract<Row, { kind: 'call' }>; session: string }) {
  const open = useOpened(session).open.has(row.key)
  return (
    <section aria-label="Voice call" className="selectable w-full max-w-[440px] rounded-md border border-border bg-card px-3.5 py-3 text-row leading-normal break-words">
      <p className="font-medium text-foreground">{row.acted ? "Here's what we did:" : "Here's what we talked about:"}</p>
      <p className="mt-0.5 mb-1.5 text-hint text-faint">Voice · {row.length}</p>
      <ul>
        {row.done.map((line, at) => (
          <li key={at} className="flex gap-2 pl-1">
            <span aria-hidden className="mt-[0.65em] size-1 shrink-0 rounded-full bg-icon" />
            <span className="min-w-0 flex-1">{line}</span>
          </li>
        ))}
      </ul>
      {row.turns.length > 0 && (
        <button type="button" aria-expanded={open} onClick={() => setFold(session, row.key, !open)} className="transition-state mt-2 flex items-center gap-1.5 rounded-xs text-hint text-muted-foreground hover:text-foreground">
          <Chevron open={open} />
          Transcript
          {row.startedAt !== undefined && <span className="text-faint">{timeOfDay(new Date(row.startedAt).toISOString())}</span>}
        </button>
      )}
      <Collapse open={open} room="at-once">
        <dl className="mt-2 flex flex-col gap-1.5">
          {row.turns.map((turn, at) => (
            <div key={at} className="flex gap-1.5">
              <dt className="shrink-0 text-hint text-faint">{turn.who === 'you' ? 'You' : 'Nexus'}</dt>
              <dd className="min-w-0 flex-1">{turn.text}</dd>
            </div>
          ))}
        </dl>
      </Collapse>
    </section>
  )
}
