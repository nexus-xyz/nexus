import { useEffect, useRef, useState } from 'react'
import { Plus, SquareTerminal, X } from 'lucide-react'
import { CLOSABLE, closeTab, openTool, useOpenTabs } from '@/models/pane'
import { commands, type Tool, tools } from '@/models/registry'
import { focusAddress } from '@/models/web'
import { useFollow } from '@/models/workbench/follow'
import { cn } from '@/lib/cn'
import { Icon, IconButton, Menu, MenuContent, MenuItem, MenuTrigger, Tabs, TabsList, TabsTrigger } from '@/ui'
import { Dot } from './Dot'
import { useCaption, useMarks, useTools } from './entries'

/** The room a named tab takes, about: its padding, 7 px a letter and what it says beside its name. */
const widthOf = ({ label, id }: Tool, says: boolean) => 22 + 7 * label.length + (says ? 16 : 0) + (CLOSABLE.has(id) ? 24 : 0)

/** The tabs of the pane, with "+" for what is not open. `onPick`: the person chose a tab. */
export function TabStrip({ session, tool, onPick }: { session: string; tool: string; onPick(): void }) {
  const listed = useTools(session)
  // A tool that the layout hides has its tab while it is open: the agent or the palette opened it.
  const here = tools.get(tool)
  const offered = here && !listed.includes(here) && here.when?.(session) !== false ? [...listed, here] : listed
  const opened = useOpenTabs(session)
  const shown = [...offered.filter(({ id }) => !CLOSABLE.has(id)), ...(opened ?? []).flatMap((one) => offered.filter(({ id }) => id === one))]
  const more = offered.filter((one) => CLOSABLE.has(one.id) && !opened?.includes(one.id))
  const dots = useFollow((s) => s.dots[session])
  const mark = useMarks(session)
  const caption = useCaption(session)
  const box = useRef<HTMLDivElement>(null)
  const [room, setRoom] = useState(Infinity)
  useEffect(() => {
    const watch = new ResizeObserver(([entry]) => setRoom(entry!.contentRect.width))
    watch.observe(box.current!)
    return () => watch.disconnect()
  }, [])
  // Too narrow for the names: only the open one has its name. The others are icons, named for the pointer and the screen reader.
  const says = (id: string) => Object.values(mark(id)).some(Boolean) || (id !== tool && !!dots?.[id])
  const compact = shown.reduce((sum, one) => sum + widthOf(one, says(one.id)), 32) > room
  useEffect(() => {
    // A block: new Chrome's scrollIntoView answers a promise, which React would take for a cleanup and crash.
    box.current?.querySelector('[role=tab][data-state=active]')?.parentElement?.scrollIntoView({ inline: 'nearest', block: 'nearest' })
  }, [tool, compact])
  const close = (id: string) => {
    closeTab(session, id, shown.find((one) => one.id !== id)!.id)
    requestAnimationFrame(() => {
      if (document.activeElement === document.body) box.current?.querySelector<HTMLElement>('[role=tab][data-state=active]')?.focus()
    })
  }
  const terminal = commands.get('terminal.new')
  const newTerminal = terminal?.when?.() ? terminal : undefined

  return (
    <div ref={box} className="flex min-w-0 flex-1 items-center gap-0.5">
      <Tabs
        value={tool}
        onValueChange={(next) => {
          onPick()
          openTool(session, next)
        }}
        className="scroll-x min-w-0"
      >
        <TabsList bar>
          {shown.map(({ id, label, icon }, at) => {
            const { count, busy, waiting } = mark(id)
            // A tab that closes has its close button inside it, over the end that the tab keeps clear: the fill of the open tab is under both.
            const closes = CLOSABLE.has(id) && (!compact || id === tool)
            return (
              // The first tab, Changes, stays in reach while the strip is scrolled to the others.
              <span key={id} className={cn('group grid shrink-0 items-center *:[grid-area:1/1]', at === 0 && compact && 'sticky left-0 z-10 rounded-control bg-cover')}>
                <TabsTrigger value={id} className={cn('focus-visible:-outline-offset-2', compact ? 'px-2!' : 'px-2.5!', closes && 'pr-7!', at === 0 && compact && 'rounded-control data-[state=active]:bg-selected')} aria-label={compact ? label : undefined} title={compact ? label : undefined} onKeyDown={(e) => e.key === 'Delete' && CLOSABLE.has(id) && close(id)}>
                  {compact && <Icon icon={icon} />}
                  {(!compact || id === tool) && label}
                  {count !== undefined && <span className="text-xs text-muted-foreground">{count}</span>}
                  {((id !== tool && dots?.[id]) || busy || waiting) && <Dot busy={busy} waiting={waiting} />}
                </TabsTrigger>
                {closes && (
                  <IconButton
                    size="sm"
                    icon={X}
                    label={`Close ${label}`}
                    tooltip={false}
                    // A tab in the back shows it for the pointer or the keys, as a browser's tabs do; a finger has no hover.
                    className={cn('mr-1 justify-self-end focus-visible:-outline-offset-2', id !== tool && 'opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 finger:opacity-100')}
                    onClick={() => close(id)}
                  />
                )}
              </span>
            )
          })}
        </TabsList>
      </Tabs>
      {(more.length > 0 || newTerminal) && (
        <Menu>
          <MenuTrigger asChild>
            <IconButton size="sm" icon={Plus} label="Add a tool or a terminal" />
          </MenuTrigger>
          <MenuContent>
            {more.map(({ id, label, icon }) => (
              <MenuItem key={id} icon={icon} detail={caption(id)} movesFocus={CLOSABLE.has(id)} onSelect={() => (onPick(), openTool(session, id), id === 'browser' && focusAddress())}>
                {label}
              </MenuItem>
            ))}
            {newTerminal && (
              <MenuItem icon={SquareTerminal} detail={caption('terminal')} movesFocus onSelect={newTerminal.run}>
                New terminal
              </MenuItem>
            )}
          </MenuContent>
        </Menu>
      )}
    </div>
  )
}
