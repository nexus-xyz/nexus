import { type KeyboardEvent, type ReactNode, useEffect, useRef, useState } from 'react'
import { CornerDownRight, GripVertical, Pause, Pencil, X } from 'lucide-react'
import type { QueuedMessage } from '@shared/nexus-kit/protocol/types'
import { changeQueued, holdAgain, discardMessage, holdQueued, leavingNow, type Lost, sendHeld, settleLost, takeBack, useCloudStarts, useHeldBack, useHeldMessage, useLeaving, useLive, useLost, useMustWait, usePausedHere, useSessionRow, useTheirs } from '@/models/sessions'
import { cn } from '@/lib/cn'
import { AnimatedList, Button, Icon, IconButton, TextBox, Tooltip } from '@/ui'
import { giveFiles } from '@/features/composer'
import { editLost, sendLost } from '../lost'
import { editQueued } from '../queuedEdit'
import { useCut, useResume } from '../resume'

function StartQueue({ session }: { session: string }) {
  const leaving = leavingNow(useLeaving((all) => all[session]))
  const kept = useCloudStarts((all) => !!all[session])
  const stopping = leaving?.to === 'stop' && !leaving.problem
  // Only the device that kept the start can bring the whole queue back.
  if (stopping && !kept) return null
  return <p className="flex min-h-7 items-center px-2 text-sm text-muted-foreground">{stopping ? 'These messages go back to New session' : 'Sent in this order once the agent has started'}</p>
}

/** The messages that wait for this turn to end: change, reorder, hold, send now or take back. */
/** `over`: the session takes nothing more, and ./NotSent.tsx has what waited in it. */
export function Queue({ session, over: ended }: { session: string; over?: boolean }) {
  const now = useLive(session, (s) => s.queue)
  const queue = ended ? NONE : now
  useEffect(() => holdAgain(session, queue), [session, queue])
  const [dragged, setDragged] = useState<string>()
  const [over, setOver] = useState<number>()
  const resume = useResume(session)
  /** One line says for all of them that they wait: the one here, or that of the cut turn. */
  const allWait = useCut(session) || !!resume
  const lost = useLost(session)
  const back = useHeldBack(session)
  const row = useSessionRow(session)
  const starting = row?.state === 'starting'
  // An agent of the person's own has the messages itself: nobody can change, move or take back one.
  const fixed = !!row?.customAgent
  const theirs = useTheirs(session)
  // Those the person paused themselves stay when they resume, so the line over the list does not count them.
  const held = queue.filter((one) => one.held && !theirs(one)).length + lost.length + usePausedHere(session).count
  const firstHeld = queue.findIndex((one) => one.held)
  if (queue.length === 0 && lost.length === 0 && back.length === 0) return null
  // A place in the queue starts at 1.
  const move = (message: string, to: number) => to >= 0 && to < queue.length && void changeQueued(session, message, { kind: 'move', position: to + 1 })
  return (
    // A sheet that lies behind the message box, whose top edge covers its foot. With something between them it is a card.
    <div className="animate-arrive relative mx-3 flex flex-col rounded-md bg-well p-1 ring-1 ring-ring-panel has-[+[data-bottom-bar]]:-mb-6 has-[+[data-bottom-bar]]:pb-5">
      {starting && !allWait && <StartQueue session={session} />}
      {resume && (
        <div role="status" className="flex min-h-8 items-center gap-2 pr-1 pl-2 text-sm text-muted-foreground">
          <Icon icon={Pause} size={14} className="mx-px shrink-0 text-waiting" />
          <span className="min-w-0 flex-1 fade-end">{held === 1 ? '1 message' : `${held} messages`} paused</span>
          <Button size="sm" onClick={resume}>
            Resume
          </Button>
        </div>
      )}
      <AnimatedList as="ul" ground="var(--color-well)" aria-label="Queued messages" className="scroll-y flex max-h-40 flex-col">
        {lost.map((one) => (
          <li key={one.seq} className={ROW}>
            <Waited session={session} one={one} over={ended} />
          </li>
        ))}
        {queue.map((one, at) => (
          <li
            key={one.turn}
            draggable={queue.length > 1 && !fixed}
            onDragStart={(e) => {
              e.dataTransfer.effectAllowed = 'move'
              setDragged(one.turn)
            }}
            onDragOver={(e) => dragged && (e.preventDefault(), setOver(at))}
            onDragEnd={() => (setDragged(undefined), setOver(undefined))}
            onDrop={(e) => {
              e.preventDefault()
              if (dragged && dragged !== one.turn) move(dragged, at)
              setDragged(undefined)
              setOver(undefined)
            }}
            className={cn(ROW, over === at && dragged !== one.turn && 'bg-selected', dragged === one.turn && 'opacity-50')}
          >
            {fixed ? <Fixed text={one.text} place={at + 1} /> : <Item session={session} one={one} place={queue.length > 1 ? at + 1 : undefined} paused={allWait && !theirs(one)} theirs={theirs(one)} starting={starting} behind={!one.held && firstHeld >= 0 && firstHeld < at} onMove={(by) => move(one.turn, at + by)} />}
          </li>
        ))}
        {back.map((id) => (
          <li key={id} className={ROW}>
            <HeldBack session={session} id={id} allWait={allWait} />
          </li>
        ))}
      </AnimatedList>
    </div>
  )
}

const NONE: readonly QueuedMessage[] = []
const ROW = 'group/row transition-state relative flex min-h-8 shrink-0 items-center gap-2 rounded-control px-2 text-sm hover:bg-hover has-focus-visible:bg-hover has-[textarea]:bg-transparent!'

/** What a row says. It makes room for the buttons while they show. */
const Words = ({ onEdit, children, end }: { onEdit(): void; children: ReactNode; end?: ReactNode }) => (
  <span className="flex min-w-0 flex-1 items-center gap-2 group-has-focus-visible/row:mr-38 group-hover/row:mr-38 [@media(hover:none)]:mr-38 phone:mr-46! [@media(hover:none)]:grid [@media(hover:none)]:grid-cols-1 [@media(hover:none)]:gap-0">
    <span title={typeof children === 'string' ? children : undefined} className="min-w-0 flex-1 fade-end text-foreground" onDoubleClick={onEdit}>
      {children}
    </span>
    {end}
  </span>
)

/** On a screen without hover, keep the buttons in view beside the message. */
const Actions = ({ onEdit, onSend, onRemove, children }: { onEdit(): void; onSend?(): void; onRemove(): void; children?: ReactNode }) => (
  <span className="transition-state absolute inset-y-0 right-1 flex items-center gap-0.5 opacity-0 group-has-focus-visible/row:opacity-100 group-hover/row:opacity-100 [@media(hover:none)]:opacity-100">
    {onSend && (
      <Button size="sm" variant="ghost" className="mr-0.5" onClick={onSend}>
        Send now
      </Button>
    )}
    {children}
    <IconButton icon={Pencil} label="Edit" size="sm" onClick={onEdit} />
    <IconButton icon={X} label="Remove" size="sm" onClick={onRemove} />
  </span>
)

/** One that waited when the agent went. It goes out again only when the person says. */
function Waited({ session, one, over }: { session: string; one: Lost; over?: boolean }) {
  const edit = () => editLost(session, one)
  return (
    <>
      <Icon icon={CornerDownRight} size={14} className="mx-px shrink-0 text-faint" />
      <Words onEdit={edit}>{one.text || (one.images.length === 1 ? 'Image' : `${one.images.length} images`)}</Words>
      <Actions onEdit={edit} onSend={over ? undefined : () => void sendLost(session, [one])} onRemove={() => settleLost(session, one.seq)} />
    </>
  )
}

/** One that has not left this device, because the one before it has no answer yet. */
function HeldBack({ session, id, allWait }: { session: string; id: string; allWait: boolean }) {
  const held = useHeldMessage(id)
  if (!held) return null
  const { one: { text, attachments, paused }, refused } = held
  // With all of them paused, the line over them says it once.
  const waits = !!paused && !allWait
  const edit = () => giveFiles(session, takeBack(id)?.files ?? [])
  return (
    <>
      <Icon icon={waits ? Pause : CornerDownRight} size={14} className={cn('mx-px shrink-0', waits ? 'text-waiting' : 'text-faint')} />
      <Words onEdit={edit} end={!(paused && allWait) && <span className="shrink-0 text-xs text-muted-foreground">{paused ? 'Paused' : refused ? "The message before it wasn't sent" : 'Waits for the message before it'}</span>}>
        {text || (attachments.length === 1 ? '1 file' : `${attachments.length} files`)}
      </Words>
      <Actions onEdit={edit} onSend={() => sendHeld(id)} onRemove={() => discardMessage(id)} />
    </>
  )
}

const Fixed = ({ text, place }: { text: string; place: number }) => (
  <>
    <span className="flex size-4 shrink-0 items-center justify-center text-xs text-faint tabular-nums">{place}</span>
    <span title={text} className="min-w-0 flex-1 fade-end text-foreground">{text}</span>
  </>
)

/** `place`: which one it is, when there are more. `behind`: a paused message comes before it, and the order is kept. */
function Item({ session, one: { turn, text, held, error }, place, paused, theirs, starting, behind, onMove }: { session: string; one: QueuedMessage; place?: number; paused: boolean; theirs: boolean; starting: boolean; behind: boolean; onMove(by: number): void }) {
  const working = useLive(session, (s) => s.turn !== undefined)
  // The person sent it to be read now, and this agent reads nothing before its turn ends.
  const mustWait = useMustWait((all) => !!all[turn]) && working && !held
  const [draft, setDraft] = useState<string>()
  const editing = useRef<{ edit: ReturnType<typeof editQueued>; text: string }>(undefined)
  const start = () => {
    editing.current = { edit: editQueued(session, turn, { text, held, theirs }), text }
    setDraft(text)
  }
  /** `keep`: take what is typed. */
  const finish = (keep: boolean) => {
    const open = editing.current
    editing.current = undefined
    setDraft(undefined)
    void open?.edit.end(keep ? open.text : undefined)
  }
  const save = () => finish(true)
  // The row goes while it is being changed: the message was sent, or the person went elsewhere.
  useEffect(
    () => () => {
      void editing.current?.edit.end(editing.current.text)
      editing.current = undefined
      setDraft(undefined)
    },
    [],
  )
  const press = (e: KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return
    if (e.key === 'Enter' && !e.shiftKey) save()
    else if (e.key === 'Escape') finish(false)
    else return
    e.preventDefault()
    e.stopPropagation()
  }
  // As the message box: Enter saves, Shift+Enter starts a new line, and it grows with its text.
  if (draft !== undefined) return <TextBox autoFocus rows={1} aria-label="Edit the queued message" value={draft} onChange={(e) => {
    if (editing.current) {
      editing.current.text = e.target.value
      editing.current.edit.typed(e.target.value)
    }
    setDraft(e.target.value)
  }} onFocus={({ currentTarget: box }) => box.setSelectionRange(box.value.length, box.value.length)} onBlur={save} onKeyDown={press} className="selectable field-sizing-content my-0.5 max-h-36 min-w-0 flex-1 resize-none rounded-sm bg-field py-1 pr-2 pl-6 text-sm leading-normal outline-none ring-1 ring-ring-control ring-inset focus-visible:ring-ring-field" />
  // With all of them held, the line over them says it once.
  const waits = !!held && !paused
  const mark = (
    <span className="relative flex size-4 shrink-0 items-center justify-center text-xs text-faint tabular-nums">
      <span className={cn('transition-state flex', !!place && !waits && 'group-has-focus-visible/row:opacity-0 group-hover/row:opacity-0')}>
        {waits ? <><Icon icon={Pause} size={14} className="text-waiting" /><span className="sr-only">Paused</span></> : (place ?? <Icon icon={CornerDownRight} size={14} />)}
      </span>
      {place && (
        <button
          type="button"
          aria-label={`Move “${text}” with Alt and an arrow key`}
          onKeyDown={(e) => e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown') && (e.preventDefault(), onMove(e.key === 'ArrowUp' ? -1 : 1))}
          className="transition-state absolute inset-0 flex cursor-grab items-center justify-center rounded-xs text-icon opacity-0 group-has-focus-visible/row:opacity-100 group-hover/row:opacity-100 active:cursor-grabbing"
        >
          {!waits && <Icon icon={GripVertical} size={14} />}
        </button>
      )}
    </span>
  )
  return (
    <>
      {waits ? <Tooltip label="Paused">{mark}</Tooltip> : mark}
      <Words
        onEdit={start}
        end={
          error ? (
            <span className="shrink-0 text-xs text-destructive [@media(hover:none)]:wrap-anywhere" title={error.message}>
              {error.message}
            </span>
          ) : mustWait ? (
            <span className="shrink-0 text-xs text-muted-foreground">Read after this turn</span>
          ) : (
            behind && <span className="max-w-1/2 text-xs text-muted-foreground [@media(hover:none)]:max-w-full">Waits for the paused message above</span>
          )
        }
      >
        {text}
      </Words>
      <Actions onEdit={start} onSend={mustWait || starting ? undefined : () => void changeQueued(session, turn, { kind: 'sendNow' })} onRemove={() => void changeQueued(session, turn, { kind: 'cancel' })}>
        {/* While they all wait for the person, to release one is to send it: Send now says that. */}
        {!(paused && held) && <IconButton icon={Pause} label={held ? 'Resume' : 'Pause'} active={held} size="sm" onClick={() => holdQueued(session, turn, !held)} />}
      </Actions>
    </>
  )
}
