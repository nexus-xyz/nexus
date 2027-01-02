import { type KeyboardEvent, useRef } from 'react'
import { Settings, SquarePen } from 'lucide-react'
import { ideShown, leaveIde, placeNow } from '@/models/ide'
import { keyCaps } from '@/models/keys'
import { commands, type RailTab } from '@/models/registry'
import { useRoute, warmRoute } from '@/models/navigation'
import { sidebarShown, toggleSidebar } from '@/models/settings'
import { cn } from '@/lib/cn'
import { Highlight, Icon, type IconType, Tooltip } from '@/ui'
import { Person } from './Person'

// The rail: New session, the tabs, then Settings and the person at its foot.

/** Tooltips of the rail follow the pointer quickly. */
const QUICK = 120
const button = 'transition-state relative flex size-9 shrink-0 items-center justify-center rounded-control hover:text-foreground'

const warmSettings = () => warmRoute('settings')

/** `ground`: it stands on the window's ground, and not in a card. */
export function Rail({ tabs, showing, ground }: { tabs: readonly RailTab[]; showing: string; ground?: boolean }) {
  return (
    // 52 and its line: the buttons stand on whole pixels, and so does the mark behind them.
    <div className={cn('relative isolate flex shrink-0 flex-col items-center gap-1', ground ? 'min-h-0 flex-1 pt-0.5 [--color-sidebar:var(--color-ground)]' : 'w-[53px] border-r border-border pt-1 pb-2')}>
      {/* One mark for the whole rail: it goes from tab to tab, and down to Settings. */}
      <Highlight of="[data-active]" />
      <Action command="session.new" icon={SquarePen} />
      <Tabs tabs={tabs} showing={showing} />
      <div className="flex-1" />
      <Action command="settings.open" icon={Settings} current={useRoute().name === 'settings'} warm={warmSettings} />
      <Person />
    </div>
  )
}

/** `current`: its page is open, and has the mark. New session never has it: it makes something, and is no place to be in. */
function Action({ command, icon, current, warm }: { command: string; icon: IconType; current?: boolean; warm?(): void }) {
  const entry = commands.get(command)
  if (!entry) return null
  return (
    <Tooltip side="right" delay={QUICK} label={entry.label} shortcut={entry.keys ? keyCaps(entry.keys) : undefined}>
      <button type="button" aria-label={entry.label} aria-current={current || undefined} data-active={current || undefined} onPointerEnter={warm} onFocus={warm} onClick={entry.run} className={cn(button, current ? 'text-foreground' : 'text-icon hover:bg-hover active:bg-pressed')}>
        <Icon icon={icon} size={18} />
      </button>
    </Tooltip>
  )
}

/** Arrow keys move between the tabs, and Enter or Space picks one: a tab may open a page. */
function Tabs({ tabs, showing }: { tabs: readonly RailTab[]; showing: string }) {
  const list = useRef<HTMLDivElement>(null)
  const at = tabs.findIndex((tab) => tab.id === showing)
  const onKeyDown = (event: KeyboardEvent) => {
    const all = [...list.current!.querySelectorAll<HTMLElement>('[role="tab"]')]
    const from = all.indexOf(document.activeElement as HTMLElement)
    const to = { ArrowUp: from - 1, ArrowDown: from + 1, Home: 0, End: all.length - 1 }[event.key]
    if (to === undefined || from < 0) return
    event.preventDefault()
    all[(to + all.length) % all.length]!.focus()
  }
  return (
    <div ref={list} role="tablist" aria-label="Sidebar" aria-orientation="vertical" onKeyDown={onKeyDown} className="relative flex flex-col gap-1">
      {tabs.map((tab) => (
        // With no tab marked, the keyboard still has one to come in by.
        <Tab key={tab.id} tab={tab} selected={tab.id === showing} entry={at < 0 ? tab === tabs[0] : tab.id === showing} />
      ))}
    </div>
  )
}

const never = () => false

/** A press on the tab that is marked already asks for its list: a folded one comes back, and the IDE makes room for it. */
function showList() {
  const place = placeNow()
  if (place && ideShown()) leaveIde(place)
  if (!sidebarShown()) toggleSidebar()
}

function Tab({ tab, selected, entry }: { tab: RailTab; selected: boolean; entry: boolean }) {
  // Each tab is its own component, and a tab's hook stays the same, so the order of hooks does too.
  const useDot = tab.useDot ?? never
  const dot = useDot()
  const warm = () => tab.routes.forEach(warmRoute)
  return (
    <Tooltip side="right" delay={QUICK} label={tab.label}>
      <button
        type="button"
        role="tab"
        id={`rail-${tab.id}`}
        aria-controls="rail-panel"
        aria-selected={selected}
        data-active={selected || undefined}
        aria-label={dot ? `${tab.label}, unread` : tab.label}
        tabIndex={entry ? 0 : -1}
        onPointerEnter={warm}
        onFocus={warm}
        onClick={() => {
          tab.open()
          if (selected) showList()
        }}
        className={cn(button, selected ? 'text-foreground' : 'text-icon hover:bg-hover active:bg-pressed')}
      >
        <Icon icon={tab.icon} size={18} />
        {dot && <span aria-hidden className="absolute top-[5px] right-[5px] size-[7px] animate-pop rounded-full bg-info" />}
      </button>
    </Tooltip>
  )
}
