import { useContext, useState } from 'react'
import { showHidden } from '@shared/links'
import type { Row, Silent } from '@/models/sessions'
import { openTool } from '@/models/pane'
import { failed } from '@/models/notices'
import { changeTerminal, hasTerminals, useTerminals } from '@/models/workbench/terminals'
import { TerminalScreen } from '@/features/terminal'
import { useTick } from '@/lib/useTick'
import { cn } from '@/lib/cn'
import { now } from '@/services/core'
import { Button, Collapse, Swap } from '@/ui'
import { useFoundAt } from '../find'
import { Stored } from '../stored'
import { silentNow } from '../silentState'
import { useClosed } from './States'
import { StepRow } from './StepRow'

type Note = Extract<Row, { kind: 'note' }>

/**
 * A watched command that printed nothing for a while: a step, folded, with how the command is doing now at its end.
 * Opened, it shows the command's output and what the agent was told. Under the pointer, the end gives way to Output and
 * Stop while the command runs.
 */
export function SilentStep({ row, silent, session }: { row: Note; silent: Silent; session: string }) {
  const [open, setOpen] = useState(false)
  const found = useFoundAt(row.key)
  const [seen, setSeen] = useState<number>()
  if (found && found !== seen) {
    setSeen(found)
    setOpen(true)
  }
  const stored = useContext(Stored)
  const closed = useClosed(session) || stored
  const list = useTerminals(session, { enabled: !stored && hasTerminals(session) })
  const terminal = list.data?.find(({ id }) => id === silent.id)
  const state = silentNow(terminal, now())
  // The age of a running command moves on by the minute.
  useTick(state?.live ? 60_000 : undefined)
  const acts = !!state?.live && !closed && !terminal?.record
  const stop = () => void changeTerminal(session, silent.id, { kind: 'stop' }).catch(failed("Couldn't stop the command"))

  return (
    <div className="group/silent relative">
      <StepRow row={row.key} open={open} onPress={() => setOpen(!open)}>
        <span className="shrink-0 text-foreground">No output for {silent.minutes} min</span>
        <span className={cn('min-w-0 font-mono text-xs leading-5', open ? 'selectable break-all text-foreground' : 'truncate')}>{showHidden(silent.name || silent.id)}</span>
        {state && (
          <span className={cn('ml-auto flex min-w-24 shrink-0 items-center justify-end gap-1.5 text-xs transition-state', acts && 'group-focus-within/silent:opacity-0 group-hover/silent:opacity-0')}>
            {state.live && <span aria-hidden className="size-1.5 shrink-0 animate-breathe rounded-full bg-waiting" />}
            <Swap of={state.word}>
              <span className={cn(state.stopping ? 'shimmer' : state.failed ? 'text-destructive' : 'text-faint')}>{state.word}</span>
            </Swap>
          </span>
        )}
      </StepRow>
      {acts && (
        <div className="transition-state pointer-events-none absolute top-0 right-0 flex h-7 items-center gap-1 opacity-0 group-focus-within/silent:pointer-events-auto group-focus-within/silent:opacity-100 group-hover/silent:pointer-events-auto group-hover/silent:opacity-100 [@media(hover:none)]:pointer-events-auto [@media(hover:none)]:opacity-100">
          <Button size="sm" onClick={() => setOpen(true)}>
            Output
          </Button>
          <Button size="sm" onClick={stop}>
            Stop
          </Button>
        </div>
      )}
      {!silent.delivered && <p className="py-0.5 text-xs text-faint">The agent wasn&apos;t told{silent.why ? `: ${showHidden(silent.why)}` : '.'}</p>}
      <Collapse open={open} room="at-once" className="flex flex-col gap-1.5 pt-1 pb-2">
        {terminal && !terminal.record && (
          <div className="flex h-40 overflow-hidden rounded-control border border-border">
            <TerminalScreen session={session} terminal={terminal.id} readOnly />
          </div>
        )}
        {silent.delivered && (
          <p className="text-xs text-faint">
            Told the agent: <span className="selectable font-mono break-words text-muted-foreground">{showHidden(row.text)}</span>
          </p>
        )}
        {terminal && !stored && (
          <Button size="sm" variant="ghost" className="self-start" onClick={() => openTool(session, 'commands')}>
            Open in Commands
          </Button>
        )}
      </Collapse>
    </div>
  )
}
