import { showHidden } from '@shared/links'
import { type MouseEvent, Suspense, useContext, useState } from 'react'
import { Bot, FilePen, FileText, FolderTree, Globe, ListChecks, type LucideIcon, MessageCircleQuestion, Search, SquareTerminal, Wrench } from 'lucide-react'
import { type ToolRow, toolBodies } from '@/models/registry'
import { cn } from '@/lib/cn'
import { shortInput, splitPath } from '@/lib/agentFolder'
import { previewOutput } from '@/lib/toolText'
import { askedOf, leftToPerson, serviceOf, toolDetail, type ToolKind, toolTarget, toolWords } from '@/lib/toolWords'
import { Button, Collapse, Swap } from '@/ui'
import { stopSetup, sendOnce, useServerOf, useSessionRow } from '@/models/sessions'
import { openTool } from '@/models/pane'
import { failed, notify } from '@/models/notices'
import { call, platform } from '@/services/platform'
import { useClosed } from './States'
import { useFoundAt } from '../find'
import { Folder } from '../folder'
import { Stored } from '../stored'
import { changedLines, fileOf, fixRequest } from '../toolFile'
import { CallLogo } from './CallLogo'
import { AgentSteps } from './AgentSteps'
import { StepRow } from './StepRow'
import { canLeave, ToBackground } from './ToBackground'
import { SentFiles } from './SentFiles'

export const ICONS: Record<ToolKind, LucideIcon> = {
  command: SquareTerminal, setup: SquareTerminal, read: FileText, edit: FilePen, write: FilePen, search: Search, find: FolderTree,
  web: Globe, todo: ListChecks, plan: ListChecks, question: MessageCircleQuestion, agent: Bot, mcp: Wrench, other: Wrench,
}
/** One that waits for the person says it in the last line (NowLine), not here too. */
const NOTES: Partial<Record<ToolRow['state'], string>> = { denied: 'Denied', stopped: 'Stopped', failed: 'Failed' }

/** Keep the decision when the step closes. A remounted row still sends with the same key. */
function FixStep({ session, row, open }: { session: string; row: ToolRow; open: boolean }) {
  const [asked, setAsked] = useState(false)
  const busy = useSessionRow(session)?.busy
  if (!open || asked || busy) return null
  const ask = () => {
    setAsked(true)
    sendOnce(session, fixRequest(toolWords(row.name, row.input).done, toolDetail(row.input), row.output ?? ''), `fix:${session}:${row.key}`)
  }
  return (
    <div className="py-1">
      <Button size="sm" onClick={ask}>
        Ask the agent to fix it
      </Button>
    </div>
  )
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
  const service = serviceOf(name, input)
  // Inside a sub-agent, its paths are said from the folder it works in.
  const folder = useContext(Folder)
  const asked = shortInput(askedOf(name, input), folder)
  const running = state === 'running'
  // A plan sent back with words was not turned down.
  const note = name === 'ExitPlanMode' && state === 'denied' && row.answer ? 'Changes requested' : NOTES[state]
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
  return (
    <div>
      <StepRow row={row.key} open={open} running={running} onPress={press}>
        {service && <CallLogo service={service} />}
        <Swap of={running} className="shrink-0 self-start leading-6">
          <span className={running ? 'shimmer' : 'text-foreground'}>{running ? words.now : state === 'waiting' || state === 'denied' ? words.verb : leftToPerson(name, row.output) ? 'Asked to run' : words.done}</span>
        </Swap>
        {/* Opened, the row says it whole: a path or a command is not said a second time below. */}
        <span className={cn('min-w-0 font-mono text-xs leading-5', open ? 'selectable break-all text-foreground' : 'truncate')} title={file?.path}>{open ? toolDetail(asked) : <Target text={toolTarget(asked)} path={!!folder && !!file} />}</span>
        {(lines.added > 0 || lines.removed > 0) && (
          <span className="ml-auto flex shrink-0 gap-1.5 font-mono text-xs">
            {lines.added > 0 && <span className="text-success">+{lines.added.toLocaleString('en-US')}</span>}
            {lines.removed > 0 && <span className="text-destructive">−{lines.removed.toLocaleString('en-US')}</span>}
          </span>
        )}
        {note && <span className={cn('shrink-0 text-xs', lines.added + lines.removed === 0 && 'ml-auto', state === 'failed' ? 'text-destructive' : 'text-faint')}>{note}</span>}
      </StepRow>
      {name === 'ExitPlanMode' && row.answer && <div className="selectable text-sm break-words whitespace-pre-wrap text-foreground">{showHidden(row.answer)}</div>}
      {running && name === 'Setup' && !stored && (
        <div className="pt-1 pb-1">
          <Button size="sm" onClick={() => void stopSetup(session)}>
            Stop setup
          </Button>
        </div>
      )}
      {!stored && canLeave(session, row) && (
        <div className="pt-1 pb-1">
          <ToBackground session={session} call={row.id} />
        </div>
      )}
      {state === 'failed' && !closed && <FixStep key={row.key} session={session} row={row} open={open} />}
      {row.images && (
        <div className="pt-1 pb-1.5">
          <SentFiles images={row.images} files={[]} start />
        </div>
      )}
      <Collapse open={open} room="at-once" className="flex flex-col gap-1.5 pt-1 pb-2">
        <Suspense>
          <Changes row={row} session={session} />
        </Suspense>
      </Collapse>
      {row.children.length > 0 && <AgentSteps rows={row.children} session={session} />}
    </div>
  )
}

/** What a closed row is about. A path inside a sub-agent shows its file's name brighter than its folder. */
function Target({ text, path }: { text: string; path: boolean }) {
  if (!path) return text
  const { dir, name } = splitPath(text)
  return (
    <>
      {dir && <span className="text-faint">{dir}</span>}
      {name}
    </>
  )
}

/** A diff too long to draw at once folds to its counts. */
const FOLD_DIFF = 2000
const unfolded = new Set<string>()
function Changes({ row, session }: { row: ToolRow; session: string }) {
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
