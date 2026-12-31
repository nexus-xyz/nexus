import { useEffect, useRef, useState } from 'react'
import { SquareTerminal, X } from 'lucide-react'
import { showHidden } from '@shared/links'
import type { Terminal } from '@shared/nexus-kit/protocol/types'
import { notify } from '@/models/notices'
import { openTool } from '@/models/pane'
import { declineCommand, lineOfCommand, runCommand, statusOf, useEdits, useSending } from '@/models/workbench/commands'
import { cn } from '@/lib/cn'
import { Badge, Button, Chevron, Icon, IconButton, RunDown } from '@/ui'
import { useAim } from '@/ui/aim'
import { Decline, RequestActions, RequestText } from './Request'

/** How long a finished command stays. */
const SHOW = 5000

/** What the tray shows, when it has something (Tray.tsx). */
export function TrayCards({ session, waiting, finished, dismiss }: { session: string; waiting: readonly Terminal[]; finished: readonly Terminal[]; dismiss(id: string): void }) {
  return (
    <div className="flex flex-col gap-2">
      {finished.map((one) => (
        <Finished key={one.id} session={session} command={one} onDone={() => dismiss(one.id)} />
      ))}
      {waiting.length > 0 && <Waiting session={session} waiting={waiting} />}
    </div>
  )
}

function Finished({ session, command, onDone }: { session: string; command: Terminal; onDone(): void }) {
  const [held, setHeld] = useState(false)
  const left = useRef(SHOW)
  const done = useRef(onDone)
  useEffect(() => {
    done.current = onDone
  })
  // The pointer or the focus on the card stops the time.
  useEffect(() => {
    if (held) return
    const from = Date.now()
    const timer = setTimeout(() => done.current(), left.current)
    return () => {
      clearTimeout(timer)
      left.current = Math.max(0, left.current - (Date.now() - from))
    }
  }, [held])
  const status = statusOf(command)
  const name = showHidden(command.title || lineOfCommand(command.command ?? '').line)
  return (
    <div
      role="status"
      onPointerEnter={() => setHeld(true)}
      onPointerLeave={() => setHeld(false)}
      onFocus={() => setHeld(true)}
      onBlur={() => setHeld(false)}
      className="relative flex items-center gap-2 overflow-hidden rounded-lg border border-border bg-card py-1.5 pr-1.5 pl-3 shadow-sm"
    >
      {/* How long it stays. The pointer holds it, and the time. */}
      <RunDown ms={SHOW} held={held} className="absolute inset-x-0 bottom-0 bg-faint motion-reduce:hidden" />
      <button type="button" onClick={() => (openTool(session, 'commands'), onDone())} className="flex min-w-0 flex-1 items-center gap-2 text-left">
        <Icon icon={SquareTerminal} className="text-muted-foreground" />
        <span className="min-w-0 truncate font-mono text-xs">{name}</span>
        <Badge tone={status.tone}>{status.word}</Badge>
      </button>
      <IconButton size="sm" icon={X} label="Close" tooltip={false} onClick={onDone} />
    </div>
  )
}

function Waiting({ session, waiting }: { session: string; waiting: readonly Terminal[] }) {
  const [opened, setOpened] = useState<Record<string, boolean>>({})
  const [busy, setBusy] = useState(false)
  const [folded, setFolded] = useState(false)
  const edits = useEdits()
  const sending = useSending()
  const pending = waiting.some((one) => sending[one.id])
  // "Run all" only when everything it would run is on screen.
  const seen = waiting.every((one) => {
    const edit = edits[one.id]
    return edit === undefined ? opened[one.id] || lineOfCommand(one.command ?? '').whole : opened[one.id] && !!edit.trim()
  })
  // A row can move when its neighbours change, even when its own command stays the same.
  const place = JSON.stringify([folded, busy, waiting.map((one) => [one.id, one.command, edits[one.id], opened[one.id]])])
  const grouped = waiting.length > 1
  const aim = useAim(place, seen && !folded && !busy && !pending)
  const all = async (answer: typeof runCommand) => {
    setBusy(true)
    // The list the person saw: what comes meanwhile is not answered.
    const results = await Promise.allSettled(waiting.map((one) => answer(session, one)))
    setBusy(false)
    if (results.some(({ status }) => status === 'rejected')) notify('A command changed or was already answered. Review the remaining requests.', { tone: 'error' })
  }
  return (
    <section aria-label="Commands for you to run" className="rounded-lg border border-border bg-card shadow-sm">
      <header className="flex flex-wrap items-center gap-2 py-1.5 pr-1.5 pl-3">
        <button type="button" aria-expanded={!folded} onClick={() => setFolded(!folded)} className="touch flex min-w-52 flex-1 items-center gap-1.5 rounded-sm text-left text-sm font-medium">
          <Chevron open={!folded} className="text-faint" />
          <span className="min-w-0 text-pretty">{waiting.length === 1 ? '1 command needs your approval to run' : `${waiting.length} commands need your approval to run`}</span>
        </button>
        {busy ? (
          <span role="status" className="text-xs text-muted-foreground">
            Sending your answers…
          </span>
        ) : (
          // One command has its own two answers on its row.
          !folded &&
          grouped && (
            <>
              <Button size="sm" variant="ghost" disabled={pending} onClick={() => void all(declineCommand)}>
                Decline all
              </Button>
              {seen && (
                <Button size="sm" variant="primary" disabled={pending} {...aim(() => void all(runCommand))}>
                  Run all
                </Button>
              )}
            </>
          )
        )}
        <IconButton size="sm" icon={SquareTerminal} label="Open Commands" onClick={() => openTool(session, 'commands')} />
      </header>
      <ul hidden={folded} className="scroll-y max-h-64 overflow-y-auto border-t border-border">
        {waiting.map((one) => {
          const edit = edits[one.id]
          const raw = edit ?? one.command ?? ''
          const { line, more, whole } = lineOfCommand(raw)
          const open = !!opened[one.id]
          const label = edit === undefined && one.title && one.title !== one.command ? one.title : undefined
          // What is not all on the row is opened before it runs.
          const onRow = whole && edit === undefined
          return (
            <li key={one.id} className="border-b border-border px-1.5 py-1 last:border-0">
              <div className="flex flex-wrap items-center gap-2">
                <button type="button" aria-expanded={open} onClick={() => setOpened({ ...opened, [one.id]: !open })} className="flex min-w-40 flex-1 items-center gap-1.5 rounded-sm px-1.5 py-1 text-left hover:bg-hover">
                  <Chevron open={open} className="shrink-0 text-faint" />
                  {edit !== undefined && <Badge>Edited</Badge>}
                  {label && <span className="max-w-[45%] shrink-0 truncate text-sm font-medium">{showHidden(label)}</span>}
                  <span className={cn('min-w-0 flex-1 font-mono text-xs', open || !onRow ? 'truncate' : 'wrap-anywhere whitespace-pre-wrap')}>
                    {!open || !label ? showHidden(whole ? raw : line) : ''}
                  </span>
                  {!open && more > 0 && <span className="shrink-0 text-xs text-faint">+{more}</span>}
                </button>
                {!open &&
                  (onRow ? (
                    <RequestActions session={session} command={one} open={false} place={place} grouped={grouped} />
                  ) : (
                    <div className="flex shrink-0 gap-1.5">
                      <Decline session={session} command={one} />
                      <Button size="sm" variant={grouped ? 'secondary' : 'primary'} onClick={() => setOpened({ ...opened, [one.id]: true })}>
                        Review
                      </Button>
                    </div>
                  ))}
              </div>
              {open && (
                <div className="flex flex-col gap-1.5 px-1.5 pt-1 pb-1">
                  {one.reason && <p className="text-xs text-muted-foreground">{showHidden(one.reason)}</p>}
                  <RequestText command={one} />
                  {one.folder && <p className="truncate text-xs text-muted-foreground">{showHidden(one.folder)}</p>}
                  <div className="flex justify-end">
                    <RequestActions session={session} command={one} open place={place} grouped={grouped} />
                  </div>
                </div>
              )}
            </li>
          )
        })}
      </ul>
    </section>
  )
}
