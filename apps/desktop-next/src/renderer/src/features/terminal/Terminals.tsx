import { Fragment, type KeyboardEvent, type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { Columns2, Plus, Rows2, SquareTerminal, X } from 'lucide-react'
import type { Terminal } from '@shared/nexus-kit/protocol/types'
import { failed } from '@/models/notices'
import { panelAsked } from '@/models/workbench/panel'
import { closeTerminal, changeTerminal, type Group, groupName, hasTerminals, isListed, isShell, type Layout, MAX_SPLITS, newGroup, openTerminal, opening, reconcile, setLayout, split, terminalLimit, useLayout, useTerminals } from '@/models/workbench/terminals'
import { codeOf, sayError } from '@/models/workbench/server'
import { cn } from '@/lib/cn'
import { Button, EmptyState, IconButton, Input, Skeleton } from '@/ui'
import { TerminalScreen } from './TerminalScreen'
import { forget } from './screens'

interface TerminalsProps {
  session: string
  /** At the end of the bar. */
  trailing?: ReactNode
  /** The bar is the window's own, too. */
  titleBar?: boolean
}

/** The person's shells in the session's folder: tabs, each with up to four side by side. */
export function Terminals({ session, trailing, titleBar }: TerminalsProps) {
  // Opened by a press just now, it takes the cursor and starts a shell. One that is there again does neither.
  const [asked] = useState(() => panelAsked(session))
  const list = useTerminals(session)
  const listed = isListed(session, list)
  const layout = useLayout(session)
  const [refused, setRefused] = useState<string>()
  const [focused, setFocused] = useState<string>()
  const tabs = useRef<HTMLDivElement>(null)
  const deleting = useRef<HTMLButtonElement | null>(null)
  // Closing waits for the server. Return to the selected tab only if the person did not move on.
  useLayoutEffect(() => {
    if (!deleting.current || deleting.current.isConnected) return
    deleting.current = null
    if (document.activeElement === document.body) tabs.current?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')?.focus()
  }, [list.data])
  // Open one shell on first use. Do not reopen it after the person closes the last shell.
  const first = useRef<string>(undefined)
  const { mutate: start, isPending: starting } = useMutation({ mutationFn: newGroup, onSuccess: (made) => setFocused(made.id), onError: failed("The terminal didn't start") })
  useEffect(() => {
    if (!asked || !listed || !list.data || first.current === session || !hasTerminals(session)) return
    first.current = session
    if (list.data.some(isShell) || opening.has(session)) return
    start(session)
  }, [asked, session, start, listed, list.data])

  /** The bar stays, so that the panel can be put away whatever it says. */
  const framed = (body: ReactNode) => (
    <div className="flex h-full min-h-0 flex-col">
      <Bar titleBar={titleBar}>
        <h2 className="min-w-0 flex-1 truncate px-1 text-sm font-medium">Terminal</h2>
        {trailing}
      </Bar>
      <div className="min-h-0 flex-1">{body}</div>
    </div>
  )

  if (!hasTerminals(session))
    return framed(<EmptyState className="h-full" icon={SquareTerminal} title="Terminals aren't available" description="Update Nexus on the computer that runs this session." />)
  if (list.isPending || (starting && !list.data?.some(isShell)))
    return framed(
      <div className="flex flex-col gap-3 p-4" aria-busy aria-label="Loading terminals">
        <Skeleton width="60%" />
        <Skeleton width="40%" />
      </div>,
    )
  if (list.error) return framed(<EmptyState className="h-full" title="Couldn't load the terminals" description={sayError(list.error)} action={<Button onClick={() => void list.refetch()}>Try again</Button>} />)

  const shells = new Map(list.data.filter(isShell).map((t) => [t.id, t]))
  const now = reconcile(layout, [...shells.keys()])
  const group = now.groups.find((g) => g.id === now.active)
  const change = (next: (l: Layout) => Layout) => setLayout(session, () => next(now))
  const run = (work: Promise<unknown>) => {
    setRefused(undefined)
    work.catch((error: unknown) => {
      if (codeOf(error) === 'terminal_limit') setRefused(`At most ${terminalLimit(session)} terminals per session. Close one to open another.`)
      else failed("The terminal didn't start")(error)
    })
  }
  const open = () => {
    change((l) => l)
    run(newGroup(session).then((made) => setFocused(made.id)))
  }
  const end = async (ids: string[]) => {
    for (const id of ids) {
      forget(session, id)
      await closeTerminal(session, id).catch(failed("Couldn't close the terminal"))
    }
  }
  const restart = (old: string) =>
    run(
      openTerminal(session).then(async (made) => {
        change((l) => ({
          active: l.active,
          groups: l.groups.map((g) => ({ ...g, terminals: g.terminals.map((id) => (id === old ? made.id : id)) })),
        }))
        await end([old])
      }),
    )

  if (!group)
    return framed(
      <EmptyState
        className="h-full"
        icon={SquareTerminal}
        title="No terminal open"
        action={
          <Button variant="primary" onClick={open}>
            New terminal
          </Button>
        }
      />,
    )

  const at = now.groups.indexOf(group)
  return (
    <div className="flex h-full min-h-0 flex-col">
      <Bar titleBar={titleBar}>
        <div ref={tabs} role="tablist" aria-label="Terminals" className="scroll-x flex min-w-0 flex-1 items-center gap-0.5 overflow-x-auto">
          {now.groups.map((g, i) => (
            <Tab
              key={g.id}
              name={groupName(g, i)}
              selected={g.id === group.id}
              onSelect={() => change((l) => ({ ...l, active: g.id }))}
              onRename={(name) => {
                change((l) => ({ ...l, groups: l.groups.map((one) => (one.id === g.id ? { ...one, name } : one)) }))
                changeTerminal(session, g.terminals[0]!, { kind: 'rename', title: name }).catch(() => {})
              }}
              onClose={(from) => {
                deleting.current = from ?? null
                void end(g.terminals)
              }}
              onStep={(step) => {
                const next = (i + step + now.groups.length) % now.groups.length
                change((l) => ({ ...l, active: l.groups[next]!.id }))
                tabs.current?.querySelectorAll<HTMLElement>('[role="tab"]')[next]?.focus()
              }}
            />
          ))}
        </div>
        <IconButton icon={Columns2} label="Split right" disabled={group.terminals.length >= MAX_SPLITS} onClick={() => (change((l) => l), run(split(session, group.id, 'row')))} />
        <IconButton icon={Rows2} label="Split down" disabled={group.terminals.length >= MAX_SPLITS} onClick={() => (change((l) => l), run(split(session, group.id, 'column')))} />
        <IconButton icon={Plus} label="New terminal" onClick={open} />
        {trailing}
      </Bar>
      {refused && (
        <div role="alert" className="flex shrink-0 items-center gap-2 bg-warning/14 px-3 py-1.5 text-xs">
          <span className="min-w-0 flex-1">{refused}</span>
          <Button size="sm" onClick={() => (setRefused(undefined), void end(now.groups[0]!.terminals))}>
            Close {groupName(now.groups[0]!, 0)}
          </Button>
        </div>
      )}
      <Panes key={group.id} session={session} group={group} name={groupName(group, at)} shells={shells} focused={focused} onFocus={setFocused} takes={asked} onRestart={restart} onClose={(id) => void end([id])} />
    </div>
  )
}

const Bar = ({ titleBar, children }: { titleBar?: boolean; children: ReactNode }) => (
  <div className={cn('flex h-9 shrink-0 items-center gap-1 border-b border-border', titleBar && 'drag h-[calc(var(--spacing-bar)+var(--bar-air,0px))] pt-(--bar-air,0px)')} style={{ paddingLeft: 'calc(8px + var(--bar-lead, 0px))', paddingRight: 'calc(8px + var(--bar-trail, 0px))' }}>
    {children}
  </div>
)

interface PanesProps {
  session: string
  /** The last shell takes the cursor. */
  takes: boolean
  group: Group
  name: string
  shells: ReadonlyMap<string, Terminal>
  focused?: string
  onFocus(id: string): void
  onRestart(id: string): void
  onClose(id: string): void
}

/** The shells of one tab, with dividers to drag. */
function Panes({ session, takes, group, name, shells, focused, onFocus, onRestart, onClose }: PanesProps) {
  const box = useRef<HTMLDivElement>(null)
  // Both the shortcut and the buttons append a shell. Restoring an existing group is not a split.
  const count = useRef(group.terminals.length)
  useLayoutEffect(() => {
    if (group.terminals.length > count.current) {
      onFocus(group.terminals.at(-1)!)
      box.current?.lastElementChild?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
    }
    count.current = group.terminals.length
  }, [group.terminals, onFocus])
  const [shares, setShares] = useState<Record<string, number>>({})
  const row = group.direction === 'row'
  const share = (id: string) => shares[id] ?? 1
  const drag = (before: string, after: string, delta: number) => {
    const total = group.terminals.reduce((sum, id) => sum + share(id), 0)
    const size = (row ? box.current?.clientWidth : box.current?.clientHeight) || 1
    // 20 columns beside each other, 4 lines on top of each other.
    const least = ((row ? 160 : 90) / size) * total
    const both = share(before) + share(after)
    const first = Math.min(Math.max(share(before) + (delta / size) * total, least), both - least)
    setShares({ ...shares, [before]: first, [after]: both - first })
  }
  return (
    <div ref={box} role="tabpanel" aria-label={name} className={cn('flex min-h-0 flex-1', row ? 'flex-row overflow-x-auto' : 'flex-col overflow-y-auto')}>
      {group.terminals.map((id, i) => (
        <Fragment key={id}>
          {i > 0 && <Divider row={row} onDrag={(delta) => drag(group.terminals[i - 1]!, id, delta)} />}
          <div className={cn('group/pane relative flex', row ? 'min-w-40' : 'min-h-24')} style={{ flex: `${share(id)} 1 0` }}>
            <TerminalScreen
              session={session}
              terminal={id}
              readOnly={shells.get(id)?.state !== 'running'}
              autoFocus={focused && group.terminals.includes(focused) ? focused === id : takes && i === group.terminals.length - 1}
              onFocus={() => onFocus(id)}
              onRestart={() => onRestart(id)}
            />
            {group.terminals.length > 1 && (
              <IconButton size="sm" icon={X} label="Close this terminal" onClick={() => onClose(id)} className="absolute top-1 right-3 bg-well opacity-0 finger:opacity-100 group-hover/pane:opacity-100 focus-visible:opacity-100" />
            )}
          </div>
        </Fragment>
      ))}
    </div>
  )
}

function Divider({ row, onDrag }: { row: boolean; onDrag(delta: number): void }) {
  const last = useRef<number | null>(null)
  return (
    <div
      role="separator"
      tabIndex={0}
      aria-orientation={row ? 'vertical' : 'horizontal'}
      aria-label="Resize the terminals"
      className={cn(
        'group/split relative z-10 flex shrink-0 touch-none items-center justify-center bg-border before:absolute',
        row ? 'w-px cursor-col-resize before:inset-y-0 before:w-1.5' : 'h-px cursor-row-resize before:inset-x-0 before:h-1.5',
      )}
      onMouseDown={(e) => e.preventDefault()}
      onKeyDown={(e) => {
        const step = e.key === (row ? 'ArrowRight' : 'ArrowDown') ? 24 : e.key === (row ? 'ArrowLeft' : 'ArrowUp') ? -24 : 0
        if (!step) return
        e.preventDefault()
        onDrag(step)
      }}
      onPointerDown={(e) => {
        last.current = row ? e.clientX : e.clientY
        e.currentTarget.setPointerCapture(e.pointerId)
      }}
      onPointerMove={(e) => {
        if (last.current === null) return
        const now = row ? e.clientX : e.clientY
        onDrag(now - last.current)
        last.current = now
      }}
      onLostPointerCapture={() => (last.current = null)}
    >
      <span aria-hidden className={cn('transition-state pointer-events-none shrink-0 rounded-full bg-grip opacity-0 group-hover/split:opacity-50 group-focus-visible/split:opacity-100 group-active/split:opacity-100', row ? 'h-full w-0.5' : 'h-0.5 w-full')} />
    </div>
  )
}

function Tab({ name, selected, onSelect, onRename, onClose, onStep }: { name: string; selected: boolean; onSelect(): void; onRename(name: string): void; onClose(from?: HTMLButtonElement): void; onStep(step: number): void }) {
  const [editing, setEditing] = useState<string>()
  const tab = useRef<HTMLButtonElement>(null)
  const restore = useRef(false)
  useLayoutEffect(() => {
    if (restore.current) tab.current?.focus()
    restore.current = false
  }, [editing])
  useEffect(() => {
    if (selected) tab.current?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }, [selected])
  const save = () => {
    if (editing?.trim() && editing.trim() !== name) onRename(editing.trim())
    setEditing(undefined)
  }
  if (editing !== undefined)
    return (
      <Input
        autoFocus
        aria-label="Terminal name"
        value={editing}
        onFocus={(e) => e.target.select()}
        onChange={(e) => setEditing(e.target.value)}
        onBlur={save}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing) return
          if (e.key === 'Enter') save()
          else if (e.key === 'Escape') setEditing(undefined)
          else return
          restore.current = true
          e.preventDefault()
          e.stopPropagation()
        }}
        className="h-7 w-32 text-sm"
      />
    )
  const keys = (e: KeyboardEvent<HTMLButtonElement>) => {
    if (e.key === 'F2') setEditing(name)
    else if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') onStep(e.key === 'ArrowRight' ? 1 : -1)
    else if (e.key === 'Delete') onClose(e.currentTarget)
    else return
    e.preventDefault()
    e.stopPropagation()
  }
  return (
    <span className={cn('transition-state flex h-7 shrink-0 items-center rounded-sm pr-0.5 text-sm', selected ? 'bg-selected text-foreground' : 'text-muted-foreground hover:bg-hover')}>
      <button ref={tab} type="button" role="tab" aria-selected={selected} tabIndex={selected ? 0 : -1} title="Double-click to rename" onClick={onSelect} onDoubleClick={() => setEditing(name)} onKeyDown={keys} className="h-7 max-w-40 truncate pr-1 pl-2.5">
        {name}
      </button>
      <IconButton size="sm" icon={X} label={`Close ${name}`} tooltip={false} tabIndex={-1} onClick={() => onClose()} />
    </span>
  )
}
