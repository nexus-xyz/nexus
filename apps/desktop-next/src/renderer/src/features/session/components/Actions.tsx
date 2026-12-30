import { useState } from 'react'
import { Check, ChevronLeft, ChevronRight, Copy, GitBranch, GitFork, Pencil, RotateCcw, Undo2 } from 'lucide-react'
import { useHasMachine, useLive, useSessionRow, readBack, type Picture, type Row, startFrom, useIsSideChat } from '@/models/sessions'
import { navigate } from '@/models/navigation'
import { failed, notify, working } from '@/models/notices'
import { useIsOlder } from '@/models/older'
import { openOverlay } from '@/models/overlay'
import { IconButton } from '@/ui'
import { Markdown } from '@/ui/Markdown'
import { askAgain } from '../again'
import { startEdit } from '../editing'
import { onlyGoesOn } from '../closed'
import { answered, answerOf, questionOf } from '../conversation'
import { useCanEdit, useCanGoBack, useClosed } from './States'
import { exactTime, timeOfDay } from '@/lib/format'

type Version = NonNullable<Extract<Row, { kind: 'user' }>['earlier']>[number]

/** Copy, with a tick for a moment. */
export function CopyButton({ text, label = 'Copy' }: { text(): string | Promise<string>; label?: string }) {
  const [done, setDone] = useState(false)
  return (
    <IconButton
      icon={done ? Check : Copy}
      label={done ? 'Copied' : label}
      size="sm"
      onClick={async () => {
        try {
          const words = text()
          await navigator.clipboard.writeText(typeof words === 'string' ? words : await words)
        } catch (error) {
          return failed("Couldn't copy")(error)
        }
        setDone(true)
        setTimeout(() => setDone(false), 1400)
      }}
    />
  )
}

/** What can be done with a turn that ended: copy its answer, ask again, or go on from here in a new session. */
export function TurnActions({ session, turn, seq, latest }: { session: string; turn: string; seq: number; latest: boolean }) {
  const side = useIsSideChat(session)
  const back = useCanGoBack(session)
  const closed = useClosed(session)
  const onlyOn = onlyGoesOn(useSessionRow(session))
  const machine = useHasMachine(session)
  const older = useIsOlder(session, 'startFromSession')
  /** One press does one thing: a fork takes a moment, and a second press would make another. */
  const [busy, setBusy] = useState(false)
  // A very long turn can begin in a part that is not here yet.
  const rows = async () => (await readBack(session, (live) => !!questionOf(live.rows, turn)))?.rows ?? []
  const hasAnswer = useLive(session, (s) => answered(s.settled, turn))
  const once = (work: () => Promise<unknown>) => () => {
    setBusy(true)
    void work().finally(() => setBusy(false))
  }
  const again = once(async () => {
    const asked = questionOf(await rows(), turn)
    if (asked?.seq !== undefined) await askAgain(session, { seq: asked.seq, text: asked.text, images: asked.images })
  })
  const [forking, setForking] = useState(false)
  const fork = once(async () => {
    setForking(true)
    const id = await startFrom(session, { kind: 'fork', after: seq })
    setForking(false)
    if (id) navigate('session', { session: id })
  })
  return (
    <>
      {hasAnswer && <CopyButton label="Copy answer" text={async () => answerOf(await rows(), turn)} />}
      {latest && back && <IconButton icon={RotateCcw} label="Ask again" size="sm" disabled={busy} onClick={again} />}
      {!side && !closed && !onlyOn && machine && !older && <IconButton icon={GitFork} label={forking ? 'Forking…' : 'Fork from here'} size="sm" disabled={busy} onClick={fork} />}
    </>
  )
}

export function MessageActions({ session, text, images, seq, at }: { session: string; text: string; images: readonly Picture[]; seq?: number; at?: string }) {
  const [starting, setStarting] = useState(false)
  const side = useIsSideChat(session)
  const back = useCanGoBack(session)
  const edits = useCanEdit(session)
  const running = useLive(session, (s) => s.turn !== undefined)
  const closed = useClosed(session)
  // Not from a side chat, a conversation with no machine, a plan, a session too deep or one that may start none.
  const row = useSessionRow(session)
  const machine = useHasMachine(session)
  const older = useIsOlder(session, 'startFromSession')
  const may = !older && !side && !closed && machine && !!row && !onlyGoesOn(row) && !row.archived && row.mode !== 'plan' && row.details?.orchestration !== false && !row.details?.atDepthLimit
  async function handOver() {
    setStarting(true)
    const done = working('Starting a subsession…')
    const started = await startFrom(session, { kind: 'child', text })
    done()
    setStarting(false)
    if (started) notify('Started in a subsession', { tone: 'success', action: { label: 'Open', run: () => navigate('session', { session: started }) } })
  }
  return (
    <div className="transition-state flex gap-0.5 opacity-0 group-focus-within/message:opacity-100 group-hover/message:opacity-100 [@media(hover:none)]:opacity-100">
      {at && <span className="self-center px-1 text-xs text-faint" title={exactTime(at)}>{timeOfDay(at)}</span>}
      <CopyButton label="Copy message" text={() => text} />
      {may && text && <IconButton icon={GitBranch} label="Run in a subsession" size="sm" disabled={starting} onClick={() => void handOver()} />}
      {seq !== undefined && edits && <IconButton icon={Pencil} label="Edit this message" size="sm" onClick={() => void startEdit(session, { seq, text, images })} />}
      {seq !== undefined && (back || (running && !closed && !onlyGoesOn(row))) && <IconButton icon={Undo2} label={running ? 'Rewind once the agent finishes' : 'Rewind to here'} size="sm" aria-disabled={running || undefined} className="aria-disabled:opacity-40" onClick={running ? undefined : () => openOverlay('rewind', { session, seq, text, images })} />}
    </div>
  )
}

/** The versions of a message that a rewind replaced. They are only for reading. */
export function Versions({ earlier }: { earlier: readonly Version[] }) {
  const total = earlier.length + 1
  const [at, setAt] = useState(total - 1)
  const old = earlier[at]
  return (
    <div className="flex w-full flex-col items-end gap-1">
      <div className="flex items-center gap-0.5 text-xs text-faint">
        <IconButton icon={ChevronLeft} label="Previous version" size="sm" disabled={at === 0} onClick={() => setAt(at - 1)} />
        <span>
          Version {at + 1} of {total}
        </span>
        <IconButton icon={ChevronRight} label="Next version" size="sm" disabled={at === total - 1} onClick={() => setAt(at + 1)} />
      </div>
      {old && (
        <div role="note" aria-label={`Version ${at + 1}, replaced`} className="w-full rounded-md bg-well px-3 py-2">
          <div className="opacity-70">
            <div className="selectable mb-3 ml-auto w-fit max-w-[80%] rounded-md bg-bubble px-3.5 py-2 text-left break-words whitespace-pre-wrap text-foreground">{old.text}</div>
            {old.answer && <Markdown text={old.answer} />}
          </div>
          <div className="flex items-center justify-end gap-2 pt-1 text-xs text-faint">
            Replaced by version {total}. This version is read-only.
            <button type="button" className="focus-ring rounded-sm text-muted-foreground hover:text-foreground" onClick={() => setAt(total - 1)}>
              Back to latest
            </button>
          </div>
        </div>
      )}
    </div>
  )
}
