import { showHidden } from '@shared/links'
import type { ToolRow } from '@/models/registry'
import { cn } from '@/lib/cn'
import { type DiffLine, diffRows, SPARE } from '@/lib/toolText'

const text = (value: unknown) => (typeof value === 'string' ? value : '')
const MAX = 400

/** What an edit changed, line by line. */
export function EditBody({ row: { input, output, state } }: { row: ToolRow }) {
  return (
    <>
      <Diff input={input} />
      {state === 'failed' && output && <div className="text-xs text-destructive">{output}</div>}
    </>
  )
}

/** `whole`: every line in full, for a request that the person has to read before it runs. */
export function Diff({ input, whole, inRow }: { input: Record<string, unknown>; whole?: boolean; inRow?: boolean }) {
  const edits = Array.isArray(input.edits) ? (input.edits as Record<string, unknown>[]) : [input]
  const lines = edits.flatMap((edit) => diffRows(text(edit.old_string), text(edit.new_string) || text(edit.content)))
  if (whole)
    return (
      <div className="text-xs leading-[18px]">
        {lines.map((line, at) => (
          <Line key={at} line={line} whole inRow={inRow} />
        ))}
      </div>
    )
  const cut = lines.length > MAX + SPARE
  return (
    <>
      <div className="selectable max-h-80 shrink overflow-auto rounded-control border border-border bg-well font-mono text-xs leading-5">
        {/* As wide as the longest line, so that a line's fill goes all the way when it is scrolled. */}
        <div className="w-max min-w-full py-1">
          {lines.slice(0, cut ? MAX : lines.length).map((line, at) => (
            <Line key={at} line={line} />
          ))}
        </div>
        {cut && <div className="border-t border-border px-3 py-1 text-faint">… {lines.length - MAX} more lines</div>}
      </div>
    </>
  )
}

/** The lines alone, for a place that has a ground and a scroll of its own. `most`: no more than these, from the first that changed. */
export function DiffLines({ input, most }: { input: Record<string, unknown>; most?: number }) {
  const edits = Array.isArray(input.edits) ? (input.edits as Record<string, unknown>[]) : [input]
  const lines = edits.flatMap((edit) => diffRows(text(edit.old_string), text(edit.new_string) || text(edit.content)))
  // One line before it says where it is.
  const from = most ? Math.max(0, lines.findIndex(({ sign }) => sign !== ' ') - 1) : 0
  return lines.slice(from, from + (most ?? MAX)).map((line, at) => <Line key={at} line={line} />)
}

const TONE = { '+': 'bg-success/10 text-foreground', '-': 'bg-destructive/10 text-foreground', ' ': 'text-muted-foreground' }
const Line = ({ line: { sign, text }, whole, inRow }: { line: DiffLine; whole?: boolean; inRow?: boolean }) => (
  <div className={cn('flex', whole ? 'break-words whitespace-pre-wrap' : 'pr-3 pl-1 whitespace-pre', inRow && 'py-px pr-2 pl-0.5', TONE[sign])}>
    <span aria-hidden={sign === ' ' || undefined} className={cn('w-5 shrink-0 text-center select-none', whole && (inRow ? 'mr-3 w-4!' : 'w-4 text-left'), sign === '+' ? 'text-success' : sign === '-' ? 'text-destructive' : 'text-faint')}>
      {sign === '-' ? '−' : sign}
    </span>
    {whole ? <span className="min-w-0">{showHidden(text) || ' '}</span> : text || ' '}
  </div>
)
