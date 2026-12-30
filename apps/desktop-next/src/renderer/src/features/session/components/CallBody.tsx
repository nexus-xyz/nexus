import { Suspense, useState } from 'react'
import { type ToolRow, toolBodies } from '@/models/registry'
import { previewOutput } from '@/lib/toolText'
import { openTool } from '@/models/pane'
import { Button } from '@/ui'
import { changedLines } from '../toolFile'

/** A diff too long to draw at once folds to its counts. */
const FOLD_DIFF = 2000
const unfolded = new Set<string>()
/** What a call did, under its row. */
export function CallBody({ row, session }: { row: ToolRow; session: string }) {
  const [shown, setShown] = useState(() => unfolded.has(row.key))
  const { added, removed } = changedLines(row.name, row.input)
  if (added + removed <= FOLD_DIFF) return <Body row={row} />
  return (
    <>
      <div className="flex flex-wrap items-center gap-2 text-xs">
        <span className="text-success">+{added.toLocaleString('en-US')}</span>
        <span className="text-destructive">−{removed.toLocaleString('en-US')} lines</span>
        <Button size="sm" variant="ghost" onClick={() => (shown ? unfolded.delete(row.key) : unfolded.add(row.key), setShown(!shown))}>
          {shown ? 'Hide diff' : 'Show diff'}
        </Button>
        <Button size="sm" variant="ghost" onClick={() => openTool(session, 'changes')}>
          Open in Changes
        </Button>
      </div>
      {shown && <Body row={row} />}
    </>
  )
}

function Body({ row }: { row: ToolRow }) {
  const Special = toolBodies.use().find(({ tools }) => tools.includes(row.name))?.component
  // Loads on first use: without its own place to wait, the whole session would blink away.
  if (Special)
    return (
      <Suspense>
        <Special row={row} />
      </Suspense>
    )
  const command = typeof row.input.command === 'string' && row.input.command.includes('\n') ? row.input.command : undefined
  return (
    <>
      {command && <pre className={PRE}>{command}</pre>}
      {row.output === undefined ? <div className="text-xs text-faint">No result yet.</div> : row.output.trim() === '' ? <div className="text-xs text-faint">No output</div> : <Output text={row.output} />}
      {row.truncated && <div className="text-xs text-faint">Only the first 64 KiB is shown.</div>}
    </>
  )
}

const PRE = 'selectable max-h-80 overflow-auto rounded-control border border-border bg-well px-3 py-2 font-mono text-xs leading-[18px] whitespace-pre-wrap break-words text-muted-foreground'

/** The first and the last lines, and the rest when the person asks for it. */
function Output({ text }: { text: string }) {
  const [all, setAll] = useState(false)
  const { head, tail, more, total } = previewOutput(text)
  if (more === 0 || all) return <pre className={PRE}>{text.replace(/\n+$/, '')}</pre>
  return (
    <pre className={PRE}>
      {head}
      {'\n'}
      <button type="button" title={`Show all ${total.toLocaleString('en-US')} lines`} onClick={() => setAll(true)} className="transition-state -mx-3 my-1 flex w-[calc(100%+24px)] items-center gap-2 px-3 font-sans text-faint before:h-px before:w-3 before:bg-border after:h-px after:flex-1 after:bg-border hover:text-foreground">
        Show {more.toLocaleString('en-US')} more {more === 1 ? 'line' : 'lines'}
      </button>
      {tail}
    </pre>
  )
}
