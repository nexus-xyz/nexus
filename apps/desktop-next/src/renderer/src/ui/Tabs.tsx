import * as T from '@radix-ui/react-tabs'
import { type ComponentProps, createContext, Fragment, type KeyboardEvent, type ReactNode, useContext, useLayoutEffect, useRef } from 'react'
import { cn } from '@/lib/cn'
import { Highlight } from './Highlight'
import { scrollForTab, tabsFit } from './tabScroll'

// Tabs, and a choice of a few that looks the same. The raised one slides to the next. Arrow keys move between them.

const track = 'relative isolate inline-flex items-center gap-0.5 rounded-control bg-sunk p-0.5 shadow-sunk'
const one = 'transition-state inline-flex h-7 phone:h-10 items-center justify-center gap-1.5 rounded-sm px-3 text-sm whitespace-nowrap select-none hover:text-foreground disabled:opacity-45'
const small = one.replace('h-7 phone:h-10', 'touch h-6 phone:h-9').replace('px-3', 'px-2')
const raised = 'rounded-sm bg-raised shadow-raised'

/** Whether these tabs have a `TabsContent` each. Without, a tab must not name a panel: there is none of that name. */
const Panels = createContext(false)

/** `panels`: each tab has a `TabsContent`, which the tab then names for a screen reader. */
export function Tabs({ panels = false, ...props }: ComponentProps<typeof T.Root> & { panels?: boolean }) {
  return (
    <Panels value={panels}>
      <T.Root {...props} />
    </Panels>
  )
}
export const TabsContent = T.Content

/** `bar`: tabs that are a bar themselves, such as on top of a pane. No track, and a fill behind the picked one. */
export function TabsList({ children, bar, scrollTo, className }: { children: ReactNode; bar?: boolean; scrollTo?: string; className?: string }) {
  const box = useRef<HTMLDivElement>(null)
  // Only the selected tab changes the scroll position. Arrow keys can explore the others.
  useLayoutEffect(() => {
    const list = box.current
    if (!list || !scrollTo) return
    const place = () => {
      const tab = list.querySelector<HTMLElement>('[role=tab][data-state=active]')
      if (!tab) return
      const max = Math.max(0, list.scrollWidth - list.clientWidth)
      list.toggleAttribute('data-fits', tabsFit(list.scrollWidth, list.clientWidth))
      list.scrollLeft = scrollForTab({ left: tab.offsetLeft, width: tab.offsetWidth, view: list.clientWidth, max })
    }
    place()
    const sized = new ResizeObserver(place)
    sized.observe(list)
    for (const tab of list.querySelectorAll('[role=tab]')) sized.observe(tab)
    return () => sized.disconnect()
  }, [scrollTo])
  return (
    <T.List ref={box} className={cn(track, bar && 'bg-transparent! p-0! shadow-none! phone:[&_[role=tab]]:h-11', scrollTo && 'scroll-x scroll-edges-x max-w-full [&>[role=tab]]:shrink-0', className)}>
      <Highlight of='[role="tab"][data-state="active"]' look={bar ? 'rounded-control bg-selected' : raised} />
      {children}
    </T.List>
  )
}

export function TabsTrigger({ className, ...props }: ComponentProps<typeof T.Trigger>) {
  // Radix names a panel for every tab. `undefined` here takes the name away.
  const none = useContext(Panels) ? {} : { 'aria-controls': undefined }
  return <T.Trigger className={cn(one, 'text-muted-foreground data-[state=active]:text-foreground', className)} {...none} {...props} />
}

export interface SegmentedOption<V extends string> {
  value: V
  label: ReactNode
  disabled?: boolean
  /** A small button over its end, such as one that opens a menu. The label keeps clear of it. */
  end?: ReactNode
  /** It is chosen already, and pressed again. */
  onAgain?(): void
  /** It is no choice now, only a button of its own in the same place. The arrow keys pass it by. */
  instead?(look: string): ReactNode
}
export interface SegmentedProps<V extends string> {
  value: V
  onValueChange(value: V): void
  options: readonly SegmentedOption<V>[]
  /** What is chosen, for a screen reader. */
  label: string
  /** `sm`: in the foot of a menu or a picker. */
  size?: 'sm' | 'md'
  className?: string
}

/** One of two to five, all in view: a theme, a view of the diff. */
export function Segmented<V extends string>({ value, onValueChange, options, label, size = 'md', className }: SegmentedProps<V>) {
  const list = useRef<HTMLDivElement>(null)
  // A menu beside a radio and its portalled items use the arrows themselves.
  const step = (event: KeyboardEvent<HTMLButtonElement>) => {
    const by = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key]
    if (!by || event.defaultPrevented) return
    event.preventDefault()
    const able = options.filter((each) => !each.disabled && !each.instead)
    const next = able[(able.findIndex((each) => each.value === value) + by + able.length) % able.length]
    if (!next) return
    onValueChange(next.value)
    list.current?.querySelector<HTMLElement>(`[data-value="${CSS.escape(next.value)}"]`)?.focus()
  }
  return (
    <div ref={list} role="radiogroup" aria-label={label} className={cn(track, className)}>
      <Highlight of='[aria-checked="true"]' look={raised} />
      {options.map((each) => {
        const look = cn(size === 'sm' ? small : one, each.value === value ? 'text-foreground' : 'text-muted-foreground', !!each.end && 'w-full min-w-0 pr-6')
        if (each.instead) return <Fragment key={each.value}>{each.instead(look)}</Fragment>
        const radio = (
          <button key={each.value} type="button" role="radio" data-value={each.value} aria-checked={each.value === value} tabIndex={each.value === value ? 0 : -1} disabled={each.disabled} onKeyDown={step} onClick={() => (each.value === value && each.onAgain ? each.onAgain() : onValueChange(each.value))} className={look}>
            {each.label}
          </button>
        )
        return each.end ? (
          <span key={each.value} role="presentation" className="grid min-w-0 flex-1 items-center *:[grid-area:1/1]">
            {radio}
            {each.end}
          </span>
        ) : (
          radio
        )
      })}
    </div>
  )
}
