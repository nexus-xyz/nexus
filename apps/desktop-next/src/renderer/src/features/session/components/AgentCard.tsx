import { useState } from 'react'
import type { ToolRow } from '@/models/registry'
import { cn } from '@/lib/cn'
import { modelName } from '@/lib/format'
import { Button, Collapse, type Run, Spinner } from '@/ui'
import { Markdown } from '@/ui/Markdown'
import { agentLine, agentState, reportOf, runningStep } from '../agentCard'
import { callNow, liveCall } from '../callWords'
import { type AgentNode, taskNode } from '../crewTree'
import { useFoundAt } from '../find'
import { AgentStatus } from './AgentStatus'
import { AgentSteps } from './AgentSteps'
import { CallPicture } from './CallLogo'
import { LiveCall } from './LiveCall'
import { CardRow, SURFACE, UNDER } from './StepRow'

/** How a sub-agent stands, as the mark at the end of its row. */
export const RUNS: Record<AgentNode['state'], Run> = { running: 'running', needs: 'waiting', failed: 'bad', completed: 'done', stopped: 'over' }

/**
 * A sub-agent that its parent started with a Task call. Closed, it is always one line, however long it works: what it
 * does now, what it asks, or what it found. It opens to its task, its steps folded as the transcript's, and its report.
 */
export function AgentCard({ row, session }: { row: ToolRow; session: string }) {
  const [open, setOpen] = useState(false)
  const found = useFoundAt(row.key)
  const [seen, setSeen] = useState<number>()
  if (found && found !== seen) {
    setSeen(found)
    setOpen(true)
  }
  const node = taskNode(row, session)
  const state = agentState(row)
  const facts = [node.role, node.model && modelName(node.model)].filter(Boolean).join(' · ')
  return (
    <article aria-label={`Sub-agent: ${node.name}`} className={cn('p-1', SURFACE)}>
      <CardRow picture={<CallPicture of="agent" />} open={open} onPress={() => setOpen(!open)} run={RUNS[state]} waits={state === 'needs'} below facts={open && facts}>
        <span className={cn('min-w-0 truncate text-foreground', !open && NAME[state === 'needs' ? 'waits' : 'works'])}>{node.name}</span>
        {!open && <AgentLine row={row} className="flex-1" />}
        <AgentStatus node={{ ...node, state }} />
      </CardRow>
      <Collapse open={open} room="at-once" className={cn(UNDER, 'pt-1 pb-2')}>
        <AgentBody row={row} session={session} />
      </Collapse>
    </article>
  )
}

/** The name on a closed line. In a narrow card one that waits has the line to itself: what it asks is over the composer. */
export const NAME = { works: 'max-w-[45%] shrink-0', waits: 'max-w-[45%] shrink-0 @max-[480px]:max-w-none @max-[480px]:shrink @max-[480px]:grow' }

/** What a closed sub-agent says on its one line. A request is brighter; the rest is quiet. */
export function AgentLine({ row, className }: { row: ToolRow; className?: string }) {
  const state = agentState(row)
  return <LiveCall call={agentLine(row)} still={state !== 'running'} className={cn('min-w-0 gap-1.5 overflow-hidden text-sm', state === 'needs' ? 'text-foreground @max-[480px]:hidden' : 'text-muted-foreground', className)} />
}

/** An open sub-agent: its task, its steps, then what runs now or the report it ended with. */
export function AgentBody({ row, session }: { row: ToolRow; session: string }) {
  const task = typeof row.input.prompt === 'string' ? row.input.prompt : undefined
  const state = agentState(row)
  const step = runningStep(row)
  return (
    <div className="flex flex-col gap-1.5">
      {task && <Task text={task} />}
      {row.children.length > 0 && (
        // The sub-agent's own words are quieter than its parent's, behind a hairline.
        <div data-voice="agent" className="[&_[data-answer]]:border-l-2 [&_[data-answer]]:border-border [&_[data-answer]]:pl-3">
          <AgentSteps rows={row.children} session={session} />
        </div>
      )}
      {state === 'running' ? (
        <div role="status" className="flex h-7 items-center gap-2">
          <Spinner size={12} className="shrink-0" />
          <LiveCall call={step ? callNow(step, true) : liveCall(row.children.length ? 'Thinking…' : 'Starting…')} className="min-w-0 gap-2 text-sm text-muted-foreground" />
        </div>
      ) : (
        <Report row={row} />
      )}
    </div>
  )
}

function Task({ text }: { text: string }) {
  const [whole, setWhole] = useState(false)
  return (
    <div className="text-sm text-muted-foreground">
      <p className={cn('selectable whitespace-pre-wrap', !whole && 'line-clamp-2')}>{text}</p>
      {(text.length > 160 || text.includes('\n')) && (
        <button type="button" onClick={() => setWhole(!whole)} className="focus-ring rounded-sm text-xs hover:text-foreground">
          {whole ? 'Show less' : 'Show more'}
        </button>
      )}
    </div>
  )
}

/** Its last words: two lines, and the whole report on request. Its one button. */
function Report({ row }: { row: ToolRow }) {
  const [read, setRead] = useState(false)
  const report = reportOf(row)
  if (!report) return null
  return (
    <div className={cn('flex flex-col items-start gap-1', agentState(row) === 'failed' && 'text-destructive')}>
      {read ? (
        <div className="selectable w-full text-sm">
          <Markdown text={report} />
        </div>
      ) : (
        <p className="selectable line-clamp-2 text-sm text-muted-foreground">{report}</p>
      )}
      <Button size="sm" variant="ghost" className="-ml-2" aria-expanded={read} onClick={() => setRead(!read)}>
        {read ? 'Hide the report' : 'Read the report'}
      </Button>
    </div>
  )
}
