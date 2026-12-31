import { type ReactNode, useMemo, useState } from 'react'
import { Cloud, GitBranch } from 'lucide-react'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import type { ToolRow } from '@/models/registry'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { openTool } from '@/models/pane'
import { setChangesView } from '@/models/workbench/changes'
import { finishSession, type Row, updateSession, useFamily, useLists, useLive, useSessionRow, useWhole } from '@/models/sessions'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { useTick } from '@/lib/useTick'
import { agentName, modelName } from '@/lib/format'
import { cn } from '@/lib/cn'
import { AgentMark, AnimatedList, Button, Collapse, Grows, Icon, type Run, RunMark, Swap } from '@/ui'
import { forPerson, isPlan, isSecret } from '../prompts'
import { isQuestion } from '../questions'
import { ACTION_WORDS, type Action, actionsOf, attemptActions, attemptState, branchLine, type CardState, changesOf, compareHeader, fanOutOf, live, mergeWords, promptsOf, startedOf, stateOf, timeOf, WORDS } from '../subsessions'
import { CallPicture } from './CallLogo'
import { stopCrew } from './CrewLine'
import { callNow, LiveCall, liveCall } from './LiveCall'
import { Requests } from './Permission'
import { PlanBody } from './PlanBody'
import { CardRow, SURFACE, UNDER } from './StepRow'

const NO_ROWS: readonly Row[] = []

/** A `start_session` call: the card of the session it started, or the compare card of a fan-out. */
export function StartedRow({ row, session }: { row: ToolRow; session: string }) {
  const started = startedOf(row)!
  if ('refused' in started) return <Refused reason={started.refused} task={typeof row.input.prompt === 'string' ? row.input.prompt : undefined} />
  return <Started session={session} child={started.child} prompt={typeof row.input.prompt === 'string' ? row.input.prompt : undefined} />
}

function Started({ session, child, prompt }: { session: string; child: string; prompt?: string }) {
  const rows = useLive(session, (s) => s.settled)
  const family = useFamily(session)
  const attempts = useMemo(() => fanOutOf(session, child, family, promptsOf(rows)), [session, child, family, rows])
  if (!attempts) return <SubsessionCard child={child} prompt={prompt} />
  // The first attempt's call draws the card, and the others fold into it.
  return attempts[0]!.id === child ? <Compare attempts={attempts} /> : null
}

function Refused({ reason, task }: { reason: string; task?: string }) {
  const [open, setOpen] = useState(false)
  return (
    <div className={cn('p-1', SURFACE)}>
      <CardRow picture={<CallPicture of="sessions" />} open={open} onPress={() => setOpen(!open)} facts={<span className="text-destructive">Couldn&apos;t start</span>} run="bad">
        <span className="min-w-0 truncate text-foreground">{task ?? 'Subsession'}</span>
      </CardRow>
      <Collapse open={open} room="at-once" className={cn(UNDER, 'pb-2')}>
        <p className="selectable text-sm text-muted-foreground">{reason}</p>
      </Collapse>
    </div>
  )
}

const RUNS: Record<CardState, Run> = { running: 'running', needs: 'waiting', completed: 'done', failed: 'bad', stopped: 'over' }

/** Who works on it, by its mark. One that is not known yet is a session. */
const Whose = ({ row }: { row: SessionRow | undefined }) => (row?.agent ? <span className="flex size-4 items-center justify-center"><AgentMark of={row.agent} size={15} /></span> : <CallPicture of="sessions" />)

/** `more`: buttons beside its own, while it works. */
export function SubsessionCard({ child, prompt, more }: { child: string; prompt?: string; more?: ReactNode }) {
  const row = useSessionRow(child)
  const state = stateOf(row)
  const [open, setOpen] = useState(false)
  useTick(1000)
  const time = timeOf(row, state, now())
  const title = row?.title || 'Subsession'
  const changes = changesOf(row)
  const branch = branchLine(row, !live(state))
  const starting = state === 'running' && (!row || row.state === 'starting') && row?.where.kind === 'cloud'
  return (
    <article aria-label={`Subsession: ${title}`} className={cn('@container p-1', SURFACE)}>
      <CardRow
        picture={<Whose row={row} />}
        open={open}
        onPress={() => setOpen(!open)}
        run={RUNS[state]}
        below
        facts={
          <span className="flex items-center gap-2">
            {row?.agent && <Who row={row} />}
            <Swap of={starting ? 'starting' : state} className={cn(state === 'needs' ? 'text-foreground' : state === 'failed' ? 'text-destructive' : state === 'running' && !starting && '-ml-2')}>
              {starting ? <span className="shimmer">Starting in the cloud</span> : WORDS[state]}
            </Swap>
            {time && <span>{time}</span>}
          </span>
        }
      >
        <span className="min-w-0 truncate text-foreground">{title}</span>
      </CardRow>
      <Grows of={`${state} ${!!(branch || changes)}`} className={cn('flex flex-col gap-1.5 pb-1.5', UNDER)}>
        {live(state) && row && <Now child={child} state={state} agent={row.agent} />}
        {(branch || changes) && (
          <p className="animate-fade flex items-center gap-1.5 text-xs text-muted-foreground">
            <Icon icon={GitBranch} size={12} />
            {branch && <span className="min-w-0 truncate font-hint">{branch}</span>}
            <Stat row={row} />
          </p>
        )}
        <Collapse open={open && live(state)} room="at-once">
          <Running child={child} prompt={prompt} />
        </Collapse>
        <Actions child={child} state={state} more={live(state) && more} />
      </Grows>
    </article>
  )
}

/** The model that works on it, as people call it, and whether that is in the cloud. */
function Who({ row, className }: { row: SessionRow; className?: string }) {
  return (
    <span title={[agentName(row.agent), row.model].filter(Boolean).join(' · ')} className={cn('flex min-w-0 shrink-0 items-center gap-1.5', className)}>
      {row.where.kind === 'cloud' && <Icon icon={Cloud} size={13} className="shrink-0" />}
      <span className="truncate">{row.model ? modelName(row.model) : agentName(row.agent)}</span>
    </span>
  )
}

function Stat({ row }: { row: SessionRow | undefined }) {
  const changes = changesOf(row)
  if (!changes) return null
  return (
    <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
      <span className="text-success">+{changes.added}</span> <span className="text-destructive">−{changes.removed}</span> {live(stateOf(row)) ? 'so far' : `· ${changes.files === 1 ? '1 file' : `${changes.files} files`}`}
    </span>
  )
}

/** The line under a live card: what the child does now, or what it asks. */
function Now({ child, state, agent }: { child: string; state: CardState; agent?: string | null }) {
  const rows = useLive(child, (s) => s.rows)
  const all = useLive(child, (s) => s.prompts)
  const prompts = useMemo(() => all.filter(forPerson), [all])
  // Questions, plans and secrets are answered in the child. A request to do something can be answered here.
  const tools = useMemo(() => prompts.filter((one) => !isQuestion(one) && !isPlan(one) && !isSecret(one)), [prompts])
  if (state === 'needs') {
    if (tools.length)
      return (
        // In a narrow card it starts at the edge: a command that is cut cannot be allowed at once.
        <div data-prompts className="@max-[480px]:-ml-7">
          <Requests session={child} prompts={tools} agent={agent} quiet bare />
        </div>
      )
    return <p className="truncate text-sm text-muted-foreground">{prompts[0]?.summary || 'Needs your input in its own session'}</p>
  }
  const last = rows.findLast((one) => one.kind === 'tool')
  return <LiveCall still call={last?.state === 'running' ? callNow(last, true) : liveCall(last ? 'Thinking…' : 'Starting…')} className="gap-1.5 text-sm text-muted-foreground" />
}

/** The open body of a running card: its task, what it did and its plan. */
function Running({ child, prompt }: { child: string; prompt?: string }) {
  const rows = useLive(child, (s) => s.rows) ?? NO_ROWS
  // It counts what the child did, so it needs all of it.
  const counted = useWhole(child) === 'whole'
  const [whole, setWhole] = useState(false)
  const tools = rows.filter((one) => one.kind === 'tool').length
  const said = rows.findLast((one) => one.kind === 'text')
  const plan = rows.findLast((one) => one.kind === 'tool' && one.name === 'TodoWrite')
  const line = said?.kind === 'text' ? said.text.split('\n').findLast((one) => one.trim())?.replace(/^[#\-*\s]+/, '') : undefined
  return (
    <div className="flex flex-col gap-1.5">
      {prompt && (
        <div className="text-sm text-muted-foreground">
          <p className={cn('selectable whitespace-pre-wrap', !whole && 'line-clamp-2')}>{prompt}</p>
          {(prompt.length > 160 || prompt.includes('\n')) && (
            <button type="button" onClick={() => setWhole(!whole)} className="focus-ring rounded-sm text-xs hover:text-foreground">
              {whole ? 'Show less' : 'Show more'}
            </button>
          )}
        </div>
      )}
      {counted && tools > 0 && <p className="text-xs text-faint">{tools === 1 ? 'Used 1 tool' : `Used ${tools} tools`}</p>}
      {line && <p className="truncate text-sm text-muted-foreground">{line}</p>}
      {plan?.kind === 'tool' && <PlanBody row={plan} />}
    </div>
  )
}

const titleOf = (id: string) => useLists.getState().sessions.get(id)?.row.title || 'Subsession'

export async function mergeAttempt(child: string, how: 'merge' | 'keep') {
  const title = titleOf(child)
  const done = await finishSession(child, how)
  if (!done) return
  const { merge, discarded = [] } = done
  if (merge) notify(mergeWords(title, merge), merge.kind === 'conflict' ? { tone: 'error', stays: true } : { tone: 'success', action: discarded.length ? undo(discarded) : undefined })
}

const undo = (sessions: readonly string[]) => ({ label: 'Undo', run: () => sessions.forEach((id) => void updateSession(id, { archived: false })) })

export async function discardAttempt(child: string) {
  const title = titleOf(child)
  const done = await finishSession(child, 'discard')
  if (done) notify(`Archived “${title}”`, { action: undo(done.discarded ?? [child]) })
}

export function reviewDiff(child: string) {
  setChangesView(child, { against: { kind: 'base' } })
  navigate('session', { session: child })
  openTool(child, 'changes')
}

const open = (child: string) => navigate('session', { session: child })

function run(action: Action, child: string, row: SessionRow | undefined) {
  if (action === 'open' || action === 'message') return open(child)
  if (action === 'stop') return stopCrew([child])
  if (action === 'merge') return void mergeAttempt(child, 'merge')
  if (action === 'diff') return reviewDiff(child)
  if (action === 'discard') return void discardAttempt(child)
  const url = row?.details?.pullRequest
  if (url) return void call('app.openExternal', { url })
  // Its Changes has the form that opens one.
  open(child)
  openTool(child, 'changes')
}

function Actions({ child, state, more }: { child: string; state: CardState; more: ReactNode }) {
  const row = useSessionRow(child)
  if (row?.archived) return <p className="text-xs text-faint">Discarded. The branch is kept.</p>
  const actions = actionsOf(state, row)
  return (
    <div className={cn('flex flex-wrap items-center gap-1', !actions.includes('merge') && '-ml-2.5')}>
      {actions.map((action) => (
        <Button key={action} size="sm" variant={action === 'merge' ? 'primary' : 'ghost'} title={action === 'discard' ? 'Archives the session and keeps its branch.' : undefined} onClick={() => run(action, child, row)}>
          {ACTION_WORDS[action]}
        </Button>
      ))}
      {more}
    </div>
  )
}

const ATTEMPT: Record<'keep' | 'diff' | 'open', string> = { keep: 'Keep this one', diff: 'Diff', open: 'Open' }

/** One task sent to several agents or models, side by side. */
function Compare({ attempts }: { attempts: readonly SessionRow[] }) {
  useTick(1000)
  const stoppable = attempts.filter((row) => !row.archived && live(stateOf(row))).map((row) => row.id)
  return (
    <section aria-label="Attempts" className={SURFACE}>
      <header className="flex min-h-11 items-center gap-2 pr-2 pl-3.5 text-sm">
        <span className="min-w-0 flex-1 py-1.5 font-medium text-pretty text-foreground [overflow-wrap:anywhere]">{compareHeader(attempts)}</span>
        {stoppable.length > 0 && (
          <Button size="sm" variant="ghost" onClick={() => stopCrew(stoppable)}>
            Stop all
          </Button>
        )}
      </header>
      <AnimatedList as="ul" className="border-t border-ring-panel p-1">
        {attempts.map((row) => {
          const state = attemptState(row)
          const word = state === 'running' ? timeOf(row, state, now()) : state === 'discarded' ? 'Discarded' : WORDS[state === 'completed' ? 'running' : state] // a finished one says nothing: its numbers do
          return (
            <li key={row.id} className="flex min-h-9 flex-wrap items-center gap-x-3 gap-y-0.5 px-2.5 py-1 text-sm">
              <Whose row={row} />
              <span className="flex min-w-28 flex-1">
                <Who row={row} className="shrink! text-foreground" />
              </span>
              <span className={cn('text-xs', state === 'failed' ? 'text-destructive' : state === 'needs' ? 'text-foreground' : 'text-faint')}>{word}</span>
              <Stat row={row} />
              <span className="ml-auto flex shrink-0 gap-2 empty:hidden">
                {attemptActions(row).map((action) => (
                  <Button key={action} size="sm" variant="ghost" onClick={() => (action === 'keep' ? void mergeAttempt(row.id, 'keep') : action === 'diff' ? reviewDiff(row.id) : open(row.id))}>
                    {ATTEMPT[action]}
                  </Button>
                ))}
              </span>
              <RunMark run={RUNS[state === 'discarded' ? 'stopped' : state]} />
            </li>
          )
        })}
      </AnimatedList>
    </section>
  )
}
