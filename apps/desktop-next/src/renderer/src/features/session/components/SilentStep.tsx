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
import { CallPicture } from './CallLogo'
import { CardRow, UNDER } from './StepRow'
import { SURFACE } from './StepsCard'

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

  const doing = state && (
    <span className={cn('flex min-w-24 items-center justify-end gap-1.5 transition-state', acts && 'group-focus-within/silent:opacity-0 group-hover/silent:opacity-0 [@media(hover:none)]:opacity-0')}>
      {state.live && <span aria-hidden className="size-1.5 shrink-0 animate-breathe rounded-full bg-waiting" />}
      <Swap of={state.word}>
        <span className={cn(state.stopping ? 'shimmer' : state.failed && 'text-destructive')}>{state.word}</span>
      </Swap>
    </span>
  )

  return (
    <div className={cn('group/silent relative p-1', SURFACE)}>
      <CardRow picture={<CallPicture of="command" />} open={open} onPress={() => setOpen(!open)} facts={doing}>
        <span className="shrink-0 text-foreground">No output for {silent.minutes} min</span>
        <span className={cn('min-w-0 font-mono text-xs leading-5', open ? 'selectable break-all text-foreground' : 'truncate')}>{showHidden(silent.name || silent.id)}</span>
      </CardRow>
      {acts && (
        <div className="transition-state pointer-events-none absolute top-1 right-10 flex h-9 items-center gap-1 opacity-0 group-focus-within/silent:pointer-events-auto group-focus-within/silent:opacity-100 group-hover/silent:pointer-events-auto group-hover/silent:opacity-100 [@media(hover:none)]:pointer-events-auto [@media(hover:none)]:opacity-100">
          <Button size="sm" onClick={() => setOpen(true)}>
            Output
          </Button>
          <Button size="sm" onClick={stop}>
            Stop
          </Button>
        </div>
      )}
      {!silent.delivered && <p className={cn(UNDER, 'pb-1.5 text-xs text-faint')}>The agent wasn&apos;t told{silent.why ? `: ${showHidden(silent.why)}` : '.'}</p>}
      <Collapse open={open} room="at-once" className={cn(UNDER, 'flex flex-col gap-1.5 pt-1 pb-2')}>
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
