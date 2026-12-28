import { cloneElement, type FocusEvent, type PointerEvent, type ReactElement, type ReactNode, useEffect, useId, useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { create } from 'zustand'
import { useLeave } from './motion'
import { usePortalContainer } from './portal'
import { cn } from '@/lib/cn'
import { Keys, type Caps } from './Keys'

// A short label on hover or focus, with an optional shortcut. `TooltipProvider` sits once in app/.
//
// Every icon button has one, and a transcript has hundreds on the screen, so a Tooltip mounts nothing: it only adds
// its listeners to the button. The one label that shows is drawn by the provider. A Radix tooltip for each button was
// half of all that was drawn while the person scrolled (docs/ARCHITECTURE.md, "What makes it slow").

const DELAY = 500
/** Moving from one button to the next within this time shows the next label at once. */
const SKIP = 300
const GAP = 6
const EDGE = 8

type Side = 'top' | 'right' | 'bottom' | 'left'
interface Tip {
  /** The Tooltip that shows. */
  owner: string
  at: Element
  label: ReactNode
  shortcut?: Caps
  side: Side
  container?: HTMLElement
  /** It takes the place of another label: no motion. */
  next?: boolean
}

const useTip = create<{ tip?: Tip }>(() => ({}))
let timer: ReturnType<typeof setTimeout> | undefined
let waiting: string | undefined
/** The one whose button was pressed, until the pointer leaves it. */
let pressed: string | undefined
let hiddenAt = -Infinity

function show(tip: Tip) {
  clearTimeout(timer)
  waiting = undefined
  useTip.setState({ tip })
}
function hide(owner?: string) {
  if (!owner || waiting === owner) {
    clearTimeout(timer)
    waiting = undefined
  }
  const { tip } = useTip.getState()
  if (!tip || (owner && tip.owner !== owner)) return
  hiddenAt = performance.now()
  useTip.setState({ tip: undefined })
}

/** Draws the one label that shows. */
export function TooltipProvider({ children }: { children: ReactNode }) {
  const tip = useTip((s) => s.tip)
  return (
    <>
      {children}
      {tip && <Label key={tip.owner} {...tip} />}
    </>
  )
}

export interface TooltipProps {
  label: ReactNode
  shortcut?: Caps
  side?: Side
  /** One element that takes pointer and focus listeners. */
  children: ReactElement
  /** Ms of hover before it shows. */
  delay?: number
  /** Show without hover (for the gallery and screenshots). */
  open?: boolean
}

type Listeners = Partial<Record<'onPointerMove' | 'onPointerLeave' | 'onPointerDown' | 'onFocus' | 'onBlur', (event: never) => void>>

/** What the button listens to, after its own listeners. */
function listeners(own: Listeners, tip: Omit<Tip, 'at'>, delay: number) {
  const { owner } = tip
  const after =
    <E,>(name: keyof Listeners, then: (event: E) => void) =>
    (event: E) => {
      own[name]?.(event as never)
      then(event)
    }
  return {
    onPointerMove: after<PointerEvent>('onPointerMove', ({ pointerType, currentTarget: at }) => {
      const { tip: shown } = useTip.getState()
      if (pointerType === 'touch' || pressed === owner || waiting === owner || shown?.owner === owner) return
      if (shown || performance.now() - hiddenAt < SKIP) return show({ ...tip, at, next: true })
      clearTimeout(timer)
      waiting = owner
      timer = setTimeout(() => (at.isConnected ? show({ ...tip, at }) : hide(owner)), delay)
    }),
    onPointerLeave: after('onPointerLeave', () => {
      if (pressed === owner) pressed = undefined
      hide(owner)
    }),
    // A press is the answer to the label. It does not come back until the pointer does.
    onPointerDown: after('onPointerDown', () => {
      pressed = owner
      hide(owner)
    }),
    onFocus: after<FocusEvent>('onFocus', ({ currentTarget: at, target }) => target === at && pressed !== owner && target.matches(':focus-visible') && show({ ...tip, at })),
    onBlur: after('onBlur', () => hide(owner)),
  }
}

export function Tooltip({ label, shortcut, side = 'bottom', children, open, delay = DELAY }: TooltipProps) {
  const container = usePortalContainer()
  const owner = useId()
  const [target, setTarget] = useState<Element | null>(null)
  // A button that goes away, or says something else now, takes its label with it.
  const words = typeof label === 'string' ? label : ''
  useEffect(() => () => hide(owner), [owner, words])
  const tip = { owner, label, shortcut, side, container }
  const button = cloneElement(children as ReactElement<Record<string, unknown>>, listeners(children.props as Listeners, tip, delay))
  if (!open) return button
  return (
    <>
      <span ref={(node) => setTarget(node?.firstElementChild ?? null)} className="contents">
        {button}
      </span>
      {target && <Label {...tip} at={target} />}
    </>
  )
}

const OPPOSITE: Record<Side, Side> = { top: 'bottom', bottom: 'top', left: 'right', right: 'left' }

/** Where a label of `size` goes beside `at`: on `side`, or across when there is no room, and inside the window. */
export function place(at: { left: number; top: number; right: number; bottom: number }, size: { width: number; height: number }, side: Side, view: { width: number; height: number }) {
  const room: Record<Side, number> = { top: at.top - size.height, bottom: view.height - at.bottom - size.height, left: at.left - size.width, right: view.width - at.right - size.width }
  const used = room[side] < GAP + EDGE && room[OPPOSITE[side]] > room[side] ? OPPOSITE[side] : side
  const within = (value: number, length: number, all: number) => Math.round(Math.max(EDGE, Math.min(value, all - length - EDGE)))
  const upright = used === 'top' || used === 'bottom'
  const left = upright ? (at.left + at.right - size.width) / 2 : used === 'left' ? at.left - GAP - size.width : at.right + GAP
  const top = upright ? (used === 'top' ? at.top - GAP - size.height : at.bottom + GAP) : (at.top + at.bottom - size.height) / 2
  return { side: used, left: within(left, size.width, view.width), top: within(top, size.height, view.height) }
}

function Label({ owner, at, label, shortcut, side, container, next }: Tip) {
  const box = useRef<HTMLDivElement>(null)
  useLeave(() => box.current, 'quick')
  const id = useId()
  useLayoutEffect(() => {
    const node = box.current!
    // Its own size, without the way it still has to go.
    const placed = place(at.getBoundingClientRect(), { width: node.offsetWidth, height: node.offsetHeight }, side, { width: innerWidth, height: innerHeight })
    node.dataset.side = placed.side
    node.style.left = `${placed.left}px`
    node.style.top = `${placed.top}px`
  }, [at, side, label, shortcut])
  useEffect(() => {
    const before = at.getAttribute('aria-describedby')
    at.setAttribute('aria-describedby', id)
    const scrolled = ({ target }: Event) => target instanceof Node && target.contains(at) && hide(owner)
    const key = ({ key }: KeyboardEvent) => key === 'Escape' && hide(owner)
    window.addEventListener('scroll', scrolled, { capture: true, passive: true })
    window.addEventListener('keydown', key, true)
    return () => {
      if (before) at.setAttribute('aria-describedby', before)
      else at.removeAttribute('aria-describedby')
      window.removeEventListener('scroll', scrolled, true)
      window.removeEventListener('keydown', key, true)
    }
  }, [at, id, owner])
  return createPortal(
    <div ref={box} id={id} role="tooltip" data-state="open" className={cn(!next && 'animate-pop', 'pointer-events-none fixed top-0 left-0 z-50 flex w-max max-w-[calc(100vw-16px)] items-center gap-2 rounded-sm bg-lid px-2 py-1 text-xs text-foreground shadow-sm ring-1 ring-ring-menu select-none')}>
      {label}
      {shortcut && <Keys quiet caps={shortcut} className="-my-0.5" />}
    </div>,
    container ?? document.body,
  )
}
