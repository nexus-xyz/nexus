import { showHidden } from '@shared/links'
import { type MouseEvent, type ReactNode, Suspense, useContext, useEffect, useLayoutEffect, useState } from 'react'
import { part, type ToolRow } from '@/models/registry'
import { cn } from '@/lib/cn'
import { shortInput, splitPath } from '@/lib/agentFolder'
import { askedOf, isOwnCall, leftToPerson, pictureOf, serviceCall, serviceTarget, toolDetail, toolKind, toolTarget, toolWords } from '@/lib/toolWords'
import { Button, Collapse, type Run, Swap } from '@/ui'
import { stopSetup, sendOnce, useLive, useServerOf, useSessionRow } from '@/models/sessions'
import { failed, notify } from '@/models/notices'
import { now } from '@/services/core'
import { call, platform } from '@/services/platform'
import { useClosed } from './States'
import { useFoundAt } from '../find'
import { Folder } from '../folder'
import { Stored } from '../stored'
import { changedLines, fileOf, fixRequest } from '../toolFile'
import { askInRow } from '../inRow'
import { inRow } from '../prompts'
import { isBad, tookOf } from '../steps'
import { exitOf, foundOf, reasonOf } from '../toolResult'
import { CallPicture } from './CallLogo'
import { CardRow, UNDER } from './StepRow'
import { canLeave, ToBackground } from './ToBackground'

const CallBody = part(() => import('./CallBody').then((m) => m.CallBody), 'first')
const RowAsk = part(() => import('./RowAsk').then((m) => m.RowAsk), 'first')
const SentFiles = part(() => import('./SentFiles').then((m) => m.SentFiles), 'first')
const AgentSteps = part(() => import('./AgentSteps').then((m) => m.AgentSteps), 'first')

/** One that waits for the person says it in the last line (NowLine), not here too. */
const NOTES: Partial<Record<ToolRow['state'], string>> = { denied: 'Denied', stopped: 'Stopped' }
const RUNS: Record<ToolRow['state'], Run> = { running: 'running', waiting: 'waiting', done: 'done', failed: 'failed', denied: 'over', stopped: 'over' }

const CODE = new Set(['command', 'read', 'edit', 'write', 'search', 'find', 'setup'])

/** Keep the decision when the step closes. A remounted row still sends with the same key. */
function FixStep({ session, row }: { session: string; row: ToolRow }) {
  const [asked, setAsked] = useState(false)
  const busy = useSessionRow(session)?.busy
  if (asked || busy) return null
  const ask = () => {
    setAsked(true)
    const { by, done } = toolWords(row.name, row.input)
    // The words alone have no logo beside them.
    sendOnce(session, fixRequest(by && !done.startsWith(by) ? `${by} · ${done}` : done, toolDetail(row.input), row.output ?? ''), `fix:${session}:${row.key}`)
  }
  return (
    <Button size="sm" className="animate-fade" title="Ask the agent to fix it" onClick={ask}>
      Ask to fix
    </Button>
  )
}

/** The row while its question is still fetched: the composer does not ask it meanwhile. */
function Asks({ request, children }: { request: string; children: ReactNode }) {
  useLayoutEffect(() => askInRow(request), [request])
  return children
}

/** A command that runs longer than this offers to go to the background, in ms: a quick one would only flash a button. */
const SLOW = 5_000
function useSlow({ state, began = 0 }: ToolRow): boolean {
  const [slow, setSlow] = useState(false)
  useEffect(() => {
    if (state !== 'running') return
    const timer = setTimeout(() => setSlow(true), Math.max(0, began + SLOW - now()))
    return () => clearTimeout(timer)
  }, [state, began])
  return slow && state === 'running'
}

/** A tool call: one line, which opens to what it did. */
export function ToolCall({ row, session }: { row: ToolRow; session: string }) {
  const [open, setOpen] = useState(false)
  const found = useFoundAt(row.key)
  const [seen, setSeen] = useState<number>()
  if (found && found !== seen) {
    setSeen(found)
    setOpen(true)
  }
  const { name, input, state } = row
  const words = toolWords(name, input)
  const own = isOwnCall(name, input)
  const service = own ? undefined : serviceCall(name, input)?.service
  // Inside a sub-agent, its paths are said from the folder it works in.
  const folder = useContext(Folder)
  const asked = shortInput(askedOf(name, input), folder)
  const running = state === 'running'
  // What came of it fades in when it comes, and not when an old row scrolls into the page.
  const [ran] = useState(running || state === 'waiting')
  // A plan sent back with words was not turned down.
  const note = name === 'ExitPlanMode' && state === 'denied' && row.answer ? 'Changes requested' : NOTES[state]
  const bad = isBad(row)
  const slow = useSlow(row)
  const file = fileOf(name, input)
  // What it changed, once it did.
  const lines = state === 'done' ? changedLines(name, input) : { added: 0, removed: 0 }
  const local = useServerOf(session) === 'local'
  // Shown from what was stored, such as a bot's run: nothing here writes to the session.
  const stored = useContext(Stored)
  const closed = useClosed(session) || stored
  // Mod-click opens the file in the person's editor, at the line that was read.
  const press = (event: MouseEvent) => {
    if (!file || !(event.metaKey || event.ctrlKey)) return setOpen(!open)
    if (!local || !platform().has.desktop) return notify('Open in editor is available for sessions on this computer.')
    void call('app.openInEditor', { path: file.path, line: file.line }).catch(failed("Couldn't open the editor"))
  }
  const plain = own || !!service
  // Code and paths look like code. What a person would say does not.
  const code = !plain && CODE.has(toolKind(name))
  const about = plain ? serviceTarget(asked) : open ? toolDetail(asked) : toolTarget(asked)
  const reason = bad && !open ? reasonOf(row.output) : undefined
  const exit = state === 'failed' && !bad ? exitOf(row.output) : undefined
  const facts = [note, exit ? `Exit ${exit}` : state === 'failed' && !bad && 'Failed', foundOf(row), tookOf(row.ms)].filter(Boolean)
  const action =
    running && name === 'Setup' && !stored ? (
      <Button size="sm" onClick={() => void stopSetup(session)}>
        Stop setup
      </Button>
    ) : !stored && slow && canLeave(session, row) ? (
      <ToBackground session={session} call={row.id} />
    ) : state === 'failed' && !closed && (bad || open) ? (
      <FixStep key={row.key} session={session} row={row} />
    ) : undefined
  const picture = <CallPicture of={service ? `@${service}` : pictureOf(name, input)} />
  // A plan, a question, a secret and a write have cards of their own.
  const prompt = useLive(session, (s) => (state === 'waiting' && !stored ? s.prompts.find((one) => one.ask?.id === row.id && inRow(one)) : undefined))
  const line = (
      <CardRow
        picture={picture}
        open={open}
        onPress={press}
        run={bad ? 'bad' : RUNS[state]}
        waits={state === 'waiting'}
        action={action}
        facts={
          (facts.length > 0 || lines.added > 0 || lines.removed > 0) && (
            <span className={cn('flex gap-2', ran && 'animate-fade')}>
              {(lines.added > 0 || lines.removed > 0) && (
                <span className="flex gap-1.5">
                  {lines.added > 0 && <span className="text-success">+{lines.added.toLocaleString('en-US')}</span>}
                  {lines.removed > 0 && <span className="text-destructive">−{lines.removed.toLocaleString('en-US')}</span>}
                </span>
              )}
              {facts.length > 0 && <span>{facts.join(' · ')}</span>}
            </span>
          )
        }
      >
        <Swap of={running} soft className="max-w-full shrink-0 *:min-w-0 *:max-w-full">
          {words.by && <span className="sr-only">{words.by}: </span>}
          <span className={cn('truncate', running ? 'shimmer' : 'text-foreground')}>{running ? words.now : bad ? words.failed : state === 'waiting' || state === 'denied' ? words.verb : leftToPerson(name, row.output) ? 'Asked to run' : words.done}</span>
        </Swap>
        {/* Opened, the row says it whole: a path or a command is not said a second time below. */}
        {about && <span className={cn('min-w-0', code && 'font-mono text-xs', code && !open && 'leading-4', open ? cn('selectable text-foreground', code ? 'break-all' : 'break-words') : 'truncate')} title={file?.path}>{open ? showHidden(about) : <Target text={about} path={!!folder && !!file} />}</span>}
        {bad && <span className="sr-only">Failed</span>}
      </CardRow>
  )
  return (
    <div>
      {prompt ? (
        <Suspense fallback={<Asks request={prompt.requestId}>{line}</Asks>}>
          <RowAsk session={session} prompt={prompt} picture={picture} plain={line} />
        </Suspense>
      ) : (
        line
      )}
      {reason && <p className={cn(UNDER, 'selectable -mt-1 truncate pb-1.5 phone:mt-0 text-xs text-faint')} title={reason}>{showHidden(reason)}</p>}
      {name === 'ExitPlanMode' && row.answer && <div className={cn(UNDER, 'selectable pb-1.5 text-sm break-words whitespace-pre-wrap text-foreground')}>{showHidden(row.answer)}</div>}
      {row.images && (
        <div className={cn(UNDER, 'pt-1 pb-1.5')}>
          <Suspense>
            <SentFiles images={row.images} files={[]} start />
          </Suspense>
        </div>
      )}
      <Collapse open={open} room="at-once" className={cn(UNDER, 'flex flex-col gap-1.5 pt-0.5 pb-2 @max-[480px]:pl-2.5')}>
        <Suspense>
          <CallBody row={row} session={session} />
        </Suspense>
      </Collapse>
      {row.children.length > 0 && (
        <Suspense>
          <div className="pl-[38px]">
            <AgentSteps rows={row.children} session={session} />
          </div>
        </Suspense>
      )}
    </div>
  )
}

/** What a closed row is about. A path inside a sub-agent shows its file's name brighter than its folder. */
function Target({ text, path }: { text: string; path: boolean }) {
  if (!path) return showHidden(text)
  const { dir, name } = splitPath(text)
  return (
    <>
      {dir && <span className="text-faint">{showHidden(dir)}</span>}
      {showHidden(name)}
    </>
  )
}
