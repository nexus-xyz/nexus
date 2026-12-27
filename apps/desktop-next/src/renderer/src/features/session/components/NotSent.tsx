import { X } from 'lucide-react'
import { addToDraft } from '@/models/drafts'
import { flushKept } from '@/models/kept'
import { notify } from '@/models/notices'
import type { QueuedMessage } from '@shared/nexus-kit/protocol/types'
import { endWaited, hasEnded, useServerOf, useSessionRow, type Waited } from '@/models/sessions'
import { useUnsettled } from '@/models/sessions/ended'
import { Button, IconButton } from '@/ui'
import { goOn } from '../goOn'

type Queue = readonly QueuedMessage[]
const done = (session: string, turn: string, queue: Queue) => endWaited(session, turn, queue.some((one) => one.turn === turn))

/** Back into the box of a session that still takes them. */
function giveBack(session: string, all: readonly Waited[], queue: Queue) {
  addToDraft(session, all.map(({ text }) => text.trim()).filter(Boolean).join('\n\n'))
  const files = all.flatMap((one) => one.files ?? [])
  if (files.length) notify('Attach these files again', { description: files.join(', '), stays: true })
  flushKept()
  for (const { turn } of all) done(session, turn, queue)
}

/** Messages that waited for their turn when a cloud session ended (models/sessions/waited.ts). */
export function NotSent({ session, all, queue }: { session: string; all: readonly Waited[]; /** What the server still has. */ queue: Queue }) {
  const row = useSessionRow(session)
  const over = hasEnded(useServerOf(session), row?.state)
  // Another one may still turn out to be unsent, and goes with them.
  const open = useUnsettled(session, queue) && over
  return (
    <div className="mx-3 flex flex-col rounded-md bg-well p-1 ring-1 ring-ring-panel">
      <div role="status" className="flex min-h-8 items-center gap-2 pr-1 pl-2 text-sm text-muted-foreground">
        <span className="min-w-0 flex-1 text-pretty">
          {all.length === 1 ? "1 message wasn't sent" : `${all.length} messages weren't sent`}
          {over && ' before this session ended'}
        </span>
        <Button size="sm" loading={open} onClick={() => (over ? goOn(session, row?.project ?? undefined, all, queue) : giveBack(session, all, queue))}>
          {over ? 'Move to a new session' : 'Edit'}
        </Button>
      </div>
      <ul aria-label="Messages not sent" className="scroll-y flex max-h-40 flex-col">
        {all.map(({ turn, text, files }) => (
          <li key={turn} className="flex min-h-8 items-start gap-2 rounded-control py-1.5 pr-1 pl-2 text-sm">
            <span className="selectable flex min-w-0 flex-1 flex-col">
              {text && <span className="break-words whitespace-pre-wrap text-foreground">{text}</span>}
              {files && <span className="text-xs text-muted-foreground">{files.join(', ')}</span>}
            </span>
            <IconButton icon={X} label="Remove" size="sm" onClick={() => done(session, turn, queue)} />
          </li>
        ))}
      </ul>
    </div>
  )
}
