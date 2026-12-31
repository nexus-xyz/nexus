import { memo, type MouseEvent } from 'react'
import { ArchiveRestore, BellOff, Ellipsis, Laptop, Pin } from 'lucide-react'
import { movedInGroup, type SidebarRow } from '@shared/view-models'
import { EntryContextMenu, EntryItems } from '@/features/menus'
import { markOf, PullIcon, urlsOf } from '@/features/pull-request'
import { usePullFacts } from '@/models/pullFacts'
import { useWatches } from '@/models/pullWatch'
import { navigate } from '@/models/navigation'
import { fileSessions, isStart, listsOf, orderSessions, readAhead, toggleFamily, updateSession, useLists, useSessionRow, useSidebar } from '@/models/sessions'
import { wakeText } from '@/models/snooze'
import { now } from '@/services/core'
import { cn } from '@/lib/cn'
import { CloudMark } from '@/features/cloud-machines'
import { AgentMark, Badge, Checkbox, Chevron, HoverCard, Icon, IconButton, ListRow, Menu, MenuContent, MenuTrigger, ROW_TEXT, smallHit, StatusMark } from '@/ui'
import { draggedSessions, dropTarget, endDrag, startDrag, takesSession, useDropMark } from '../drag'
import { onScreen, selectTo, toggle, useSelect } from '../select'
import { asksYou, isNews } from '../rows'
import { SessionPeek } from '../peekPart'
import { DropMark } from './DropMark'

/** The mark's lane while the menu shows: up to 6 px short of its button (24 px, 4 px from the end, less the row's 8). */
const ROOM = 'group-focus-within/session:w-6.5 group-hover/session:w-6.5 group-has-data-[state=open]/session:w-6.5'
/** The same with the button that brings the row back beside it. */
const ROOM_TWO = 'group-focus-within/session:w-13 group-hover/session:w-13 group-has-data-[state=open]/session:w-13'


/** Lets go of the session that is read because the pointer is on its row. */
let leave: (() => void) | undefined
const far = () => {
  leave?.()
  leave = undefined
}
const near = (session: string, pressed?: boolean) => {
  // Pressed after it rested there: what is read already goes on, and both are let go together.
  const before = pressed ? leave : void far()
  const now = readAhead(session, pressed)
  leave = () => {
    before?.()
    now()
  }
}

interface Props {
  row: SidebarRow
  /** Its words begin where a project's name does. */
  indent?: boolean
  /** The letter of its project, for a row shown in a section. */
  letter?: string
  /** The group it is in, by key: it can be dragged, and dropped on beside its neighbours. */
  group?: string
  /** It stands under a row that says whose it is, such as Nexus's: it has no icon, and is one level in. */
  plain?: boolean
  /** It can be picked in select mode. */
  pick?: boolean
  /** It is in Snoozed or Done: the button on hover brings it back. */
  aside?: 'snoozed' | 'done'
}

/** One session. Everything it says comes from the shared model's row. */
export const SessionRow = memo(function SessionRow({ row, indent, plain, letter, ...rest }: Props) {
  // No server knows it yet: it opens, and there is nothing else to do with it.
  const begins = isStart(row.id)
  const { group, pick, aside } = begins ? {} as Partial<Props> : rest
  const { id, title, name, depth, mark, state, open, pinned, from, folded, family } = row
  const selecting = useSelect((s) => s.on && !!pick)
  const picked = useSelect((s) => s.ids.has(id))
  const drop = useDropMark(id)
  /** A reply or a limit not seen yet: a still dot, where a question pulses. */
  const news = isNews(row)
  const known = useSessionRow(id)
  const joined = useLists((s) => !!known?.project && s.joined.aliases.has(known.project))
  const computer = joined && known?.where.kind === 'local' && (known.where.name || 'This computer')
  const onCloud = known?.where.kind === 'cloud' && known.kind !== 'chat' && mark === 'idle'
  // With nothing to say at its end, the pin stands there.
  const pinRests = pinned && mark === 'idle' && !onCloud && !news
  // Nothing at its end: no mark, and no chevron of subsessions, which stands where the mark is.
  const quiet = mark === 'idle' && !pinRests && !onCloud && !news && !family.children
  const wakes = Date.parse(known?.listing?.snoozedUntil ?? '')
  // The newest read of the host, whichever view or watch made it: the same state as the session's top bar and hover card.
  const facts = usePullFacts((s) => s[id])
  const unwatched = useWatches((s) => !!s[id]?.off)
  const pull = known ? markOf(urlsOf(known), facts, unwatched) : undefined
  const pullWords = pull?.words
  const open_ = (event: MouseEvent) => {
    if (pick && event.shiftKey) return selectTo(id, onScreen(event.currentTarget))
    if (pick && (selecting || event.metaKey || event.ctrlKey)) return toggle(id)
    navigate('session', { session: id })
  }
  // A session from its own group moves beside this one; one from another group that this group takes is filed here and
  // lands beside it in the same drop, without a stop on the group's head first.
  const move = dropTarget(
    id,
    (drag, after) => {
      if (!group || drag.kind !== 'session' || drag.id === id) return
      if (drag.from !== group) {
        const target = useSidebar.getState().rail.work.groups.find(({ key }) => key === group)
        if (!target || !takesSession(target, drag.id!)) return
      }
      return after ? 'after' : 'before'
    },
    (drag, after) => {
      const target = listsOf(useSidebar.getState().rail.work).find(({ key }) => key === group)
      if (!target) return
      const moved = drag.from === group ? [drag.id!] : draggedSessions(drag)
      if (drag.from !== group) fileSessions(moved, target.kind === 'section' ? target.id : undefined)
      const order = movedInGroup(target.rows, moved, id, after)
      if (order) orderSessions(group!, order)
    },
  )
  return (
    <EntryContextMenu menu="session" about={{ session: id }}>
      <div className="group/session relative" data-needs={asksYou(row) ? '' : undefined} data-session={pick ? id : undefined} draggable={!!group} onContextMenu={begins ? (e) => e.preventDefault() : undefined} onPointerEnter={(e) => e.pointerType === 'mouse' && near(id)} onPointerLeave={far} onPointerDown={(e) => e.button === 0 && near(id, true)} onDragStart={(e) => startDrag(e, { kind: 'session', id, from: group })} onDragEnd={endDrag} {...(group ? move : {})}>
        <HoverCard off={begins} className="" card={() => <SessionPeek session={id} state={state} mark={mark} />}>
        <ListRow
          quiet
          // One that asks, or has something new, stands out as an unread letter does.
          className={cn(mark === 'you' && 'text-foreground!', !selecting && !begins && (aside ? 'finger:pr-20' : 'finger:pr-11'))}
          lead={
            selecting ? (
              <Checkbox checked={picked} onCheckedChange={() => toggle(id)} label={`Select ${name ?? title}`} className="pointer-events-none mr-0.5" />
            ) : (
              // In the column of the projects' icons, and the title in the one of their names.
              !plain && known?.agent && <AgentMark of={known.agent} size={14} className="mx-px mr-[3px]" />
            )
          }
          label={title}
          selected={selecting ? picked : open}
          indent={((indent || plain) && !selecting && (plain || !known?.agent) ? ROW_TEXT : 8) + depth * 14}
          aria-label={[title, name, state, from, pullWords].filter(Boolean).join(', ')}
          onClick={open_}
          trailing={
            <>
              {pull && (
                <span title={pull.words} className="flex shrink-0">
                  <PullIcon state={pull.state} trouble={!!pull.trouble} />
                </span>
              )}
              {name && <Badge className="max-w-[60%] truncate">{name}</Badge>}
              {wakes > now() && <span className="shrink-0 text-xs text-faint group-focus-within/session:hidden group-hover/session:hidden">{wakeText(wakes, now())}</span>}
              {computer && <span title={computer} aria-label={computer} role="img"><Icon icon={Laptop} size={12} className="text-faint" /></span>}
              {pinned && !pinRests && <Icon icon={Pin} size={12} className="text-faint" />}
              {letter && <span aria-hidden className="flex size-4 shrink-0 items-center justify-center rounded-xs bg-selected text-[10px] leading-none font-semibold text-secondary">{letter}</span>}
              {family.children > 0 && folded && <span aria-hidden className="shrink-0 text-xs text-faint tabular-nums">{family.children}</span>}
              {family.children > 0 && <span className="w-4 shrink-0 finger:w-6" />}
              {/* The lane of its mark. It pays back the gap before it: with nothing to show it takes no room, and the icons reach the
                  row's end. While the pointer or the focus is on the row it widens to the menu's buttons, and the icons move aside. */}
              <span title={news ? state : undefined} className={cn('-ml-1.5 flex h-4 shrink-0 items-center justify-end make-room', quiet ? 'w-0' : 'w-4', !selecting && !begins && (aside ? ROOM_TWO : ROOM))}>
                <span className={cn('flex', !selecting && !begins && 'transition-state group-focus-within/session:opacity-0 group-hover/session:opacity-0 group-has-data-[state=open]/session:opacity-0 finger:opacity-100!')}>
                  {pinRests ? <Icon icon={Pin} size={12} className="-mr-px -ml-px text-faint" /> : onCloud ? <CloudMark session={id} /> : <StatusMark mark={news && state !== 'Limited' ? 'unread' : mark} />}
                </span>
              </span>
            </>
          }
        />
        </HoverCard>
        {!selecting && !begins && (
          <div className="pointer-events-none absolute top-[5px] right-1 flex gap-0.5 opacity-0 finger:pointer-events-auto finger:inset-y-0 finger:right-1.5 finger:flex finger:items-center finger:opacity-100 group-hover/session:pointer-events-auto group-hover/session:opacity-100 focus-within:pointer-events-auto focus-within:opacity-100 has-data-[state=open]:pointer-events-auto has-data-[state=open]:opacity-100">
            {aside && (
              <IconButton
                icon={aside === 'snoozed' ? BellOff : ArchiveRestore}
                label={aside === 'snoozed' ? 'Unsnooze' : 'Mark as not done'}
                size="sm"
                onClick={() => void updateSession(id, aside === 'snoozed' ? { snoozedUntil: '1970-01-01T00:00:00Z' } : { settled: false })}
              />
            )}
            <Menu>
              <MenuTrigger asChild>
                <IconButton icon={Ellipsis} label={`More for ${title}`} tooltip={false} size="sm" />
              </MenuTrigger>
              <MenuContent>
                <EntryItems menu="session" about={{ session: id }} />
              </MenuContent>
            </Menu>
          </div>
        )}
        {family.children > 0 && (
          <button
            type="button"
            aria-label={folded ? `Show ${family.children} subsessions` : 'Hide subsessions'}
            aria-expanded={!folded}
            onClick={() => toggleFamily(id)}
            className={cn('transition-state absolute top-[5px] flex items-center justify-center hover:bg-hover', 'touch finger:inset-y-0 finger:my-auto', smallHit, aside ? 'right-12.5 finger:right-20' : 'right-6.5 finger:right-11', family.needsYouBelow && folded ? 'text-waiting' : 'text-icon')}
          >
            <Chevron open={!folded} />
          </button>
        )}
        <DropMark where={drop} />
      </div>
    </EntryContextMenu>
  )
})
