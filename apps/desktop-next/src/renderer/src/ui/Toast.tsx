import { type KeyboardEvent as ReactKeyboardEvent, type PointerEvent, useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Branch } from '@radix-ui/react-dismissable-layer'
import { CircleAlert, CircleCheck, X } from 'lucide-react'
import { Icon } from './Icon'
import { cn } from '@/lib/cn'
import { ghostOf, motion, travels } from './motion'

// Short notices at the bottom right, over everything: a stack, after Sonner (github.com/emilkowalski/sonner), none of its code.
// The newest is in front and the older ones look out behind it. The pointer or the focus opens the stack and stops the
// times. `<Toaster>` sits once in app/, over models/notices. What moves is in styles.css (`.toast`).
//
// Not Radix's toast: to Radix each notice is the top layer, so one that came up over an open menu or dialog took its
// Escape. The menu stayed, and the next words the person typed went to it.

/** How long a notice stays, in ms. It waits while the person is on the notices, or elsewhere. */
const LASTS = 5000
/** Swiped this far to the right or down, or this fast (px a ms), it is gone. */
const AWAY = 45
const FLICK = 0.11
/** Between two of an open stack, and how far one looks out from behind the one before it. */
const GAP = 14
/** Each one further back is this much narrower. */
const SHRINK = 0.05

export type ToastTone = 'neutral' | 'success' | 'error'
export interface ToastItem {
  id: number
  title: string
  description?: string
  tone: ToastTone
  /** No time limit. */
  stays?: boolean
  action?: { label: string; run(): void }
  /** A quieter second answer, before `action`. */
  other?: { label: string; run(): void }
}

const icons = { success: [CircleCheck, 'text-success'], error: [CircleAlert, 'text-destructive'] } as const

/** Where one lies, for the way it leaves. */
interface Lies {
  node: HTMLElement
  y: number
  height: number
}

/** It left the page: a picture of it goes down, or on in the way it was swiped. */
function leave(list: HTMLElement, { node, y, height }: Lies) {
  const ghost = ghostOf(node)
  list.append(ghost)
  const how = motion('toast-out', ghost)
  const [x, down] = [Number.parseFloat(node.style.getPropertyValue('--sx')) || 0, Number.parseFloat(node.style.getPropertyValue('--sy')) || 0]
  const to = x ? `${x + node.offsetWidth + 100}px ${y}px` : `0px ${y + down + height}px`
  // One from the back has nowhere to go: it only fades.
  const stays = node.hasAttribute('data-behind') || !travels()
  const away = ghost.animate([{ opacity: 1 }, { opacity: 0, ...(!stays && { translate: to }) }], { ...how, fill: 'forwards' })
  const gone = () => ghost.remove()
  away.finished.then(gone, gone)
  // A hidden window runs no animation.
  setTimeout(gone, how.duration + 500)
}

function Toast({ item: t, paused, onDismiss }: { item: ToastItem; paused: boolean; onDismiss(id: number): void }) {
  const left = useRef(LASTS)
  useEffect(() => {
    if (t.stays || paused) return
    const from = performance.now()
    const timer = setTimeout(() => onDismiss(t.id), left.current)
    return () => {
      clearTimeout(timer)
      left.current -= performance.now() - from
    }
  }, [t, paused, onDismiss])

  const start = useRef<{ x: number; y: number; at: number; along?: 'x' | 'y' }>(undefined)
  const by = (event: PointerEvent) => Math.max(0, start.current!.along === 'x' ? event.clientX - start.current!.x : event.clientY - start.current!.y)
  const drag = (event: PointerEvent<HTMLLIElement>) => {
    const from = start.current
    if (!from) return
    const node = event.currentTarget
    if (!from.along) {
      const [x, y] = [event.clientX - from.x, event.clientY - from.y]
      // A press on a button that shakes a little is still a press.
      if (Math.max(x, y) < 6) return
      from.along = x > y ? 'x' : 'y'
      node.setPointerCapture(event.pointerId)
      node.dataset.swipe = 'move'
    }
    node.style.setProperty(`--s${from.along}`, `${by(event)}px`)
  }
  const drop = (event: PointerEvent<HTMLLIElement>) => {
    const node = event.currentTarget
    const from = start.current
    const far = event.type === 'pointerup' && from?.along && (by(event) >= AWAY || by(event) / (performance.now() - from.at) > FLICK)
    start.current = undefined
    if (far) return onDismiss(t.id)
    delete node.dataset.swipe
    node.style.removeProperty('--sx')
    node.style.removeProperty('--sy')
  }

  const tone = t.tone === 'neutral' ? undefined : icons[t.tone]
  return (
    <li
      // `open`: the Browser keeps its website from lying over it (features/browser/Page.tsx).
      data-state="open"
      data-tone={t.tone}
      onPointerDown={(event) => void (event.button === 0 && (start.current = { x: event.clientX, y: event.clientY, at: performance.now() }))}
      onPointerMove={drag}
      onPointerUp={drop}
      onPointerCancel={drop}
      className="toast group/toast pointer-events-auto absolute inset-x-0 bottom-0 touch-none select-none"
    >
      {/* The card by itself: what has words or icons on it is never scaled. */}
      <span aria-hidden className="toast-card rounded-md bg-lid shadow-pop ring-1 ring-ring-menu" />
      <div className="toast-content absolute inset-0 overflow-clip rounded-md">
        <div data-toast-body className="flex items-center gap-3 p-4">
          {tone && <Icon icon={tone[0]} size={16} className={cn('shrink-0 self-start', tone[1])} />}
          <div role={t.tone === 'error' ? 'alert' : undefined} className="flex min-w-0 flex-1 flex-col gap-0.5">
            <div title={t.title} className="line-clamp-2 text-sm font-medium break-words text-foreground">{t.title}</div>
            {t.description && <div title={t.description} className="line-clamp-4 text-sm break-words whitespace-pre-line text-muted-foreground">{t.description}</div>}
          </div>
          {t.other && (
            <button
              type="button"
              onClick={() => {
                t.other!.run()
                onDismiss(t.id)
              }}
              className="transition-state touch h-6 phone:h-8 shrink-0 rounded-sm px-2 text-xs font-medium text-muted-foreground hover:bg-hover hover:text-foreground"
            >
              {t.other.label}
            </button>
          )}
          {t.action && (
            <button
              type="button"
              onClick={() => {
                t.action!.run()
                onDismiss(t.id)
              }}
              className="transition-state touch h-6 phone:h-8 shrink-0 rounded-sm bg-primary px-2 text-xs font-medium text-primary-foreground hover:opacity-85"
            >
              {t.action.label}
            </button>
          )}
        </div>
      </div>
      <button
        type="button"
        aria-label="Dismiss"
        onClick={() => onDismiss(t.id)}
        // 24 to press, 20 to see.
        className="toast-close touch transition-state absolute -top-2 -left-2 flex size-6 items-center justify-center rounded-full text-icon opacity-0 group-hover/toast:opacity-100 hover:text-foreground focus-visible:opacity-100 pointer-coarse:opacity-100"
      >
        <span className="flex size-5 items-center justify-center rounded-full bg-lid ring-1 ring-ring-menu">
          <Icon icon={X} size={12} />
        </span>
      </button>
    </li>
  )
}

/** Leave the actions in the active view in reach, but only in the column under the notices. */
function aboveActions(stack: HTMLElement, height: number) {
  const { left, right } = stack.getBoundingClientRect()
  let top = window.innerHeight
  for (const bar of document.querySelectorAll('[data-bottom-bar]')) {
    if (bar.closest('[inert]')) continue
    const box = bar.getBoundingClientRect()
    if (box.height && box.left < right && box.right > left && box.bottom > window.innerHeight - 96) top = Math.min(top, box.top)
  }
  const lift = top === window.innerHeight ? 0 : window.innerHeight - top + GAP
  const room = window.innerHeight - height - GAP
  stack.style.setProperty('--above-actions', `${Math.max(0, Math.min(lift, room))}px`)
}

export function Toaster({ items, onDismiss }: { items: readonly ToastItem[]; onDismiss(id: number): void }) {
  const list = useRef<HTMLOListElement>(null)
  const lying = useRef(new Map<string, Lies>())
  const [here, setHere] = useState({ pointer: false, focus: false })
  const [away, setAway] = useState({ blurred: false, hidden: document.hidden })
  const open = here.pointer || here.focus
  /** What had the focus before it came to the notices. */
  const before = useRef<HTMLElement>(null)

  // The one under the pointer or with the focus may be the last one, and then nothing says that they left.
  if (!items.length && open) setHere({ pointer: false, focus: false })
  // A screen reader says what comes into a list that is there already: the first notice comes with the list.
  const [there, setThere] = useState(false)
  useEffect(() => {
    const next = setTimeout(() => setThere(true))
    return () => clearTimeout(next)
  }, [])

  // Newest first: the one in front, and the first that Tab comes to.
  const shown = there ? [...items].reverse() : []
  const ids = shown.map((one) => one.id).join()

  // Places are set by hand: they change when a notice comes, goes or grows, and React draws nothing for them.
  useLayoutEffect(() => {
    const stack = list.current!
    const nodes = () => [...stack.querySelectorAll<HTMLElement>(':scope > li:not([data-ghost])')]
    const bodies = () => nodes().map((node) => node.querySelector<HTMLElement>('[data-toast-body]')!)
    const place = () => {
      const all = nodes()
      const heights = bodies().map((body) => body.offsetHeight)
      if (all.length) aboveActions(stack, (open ? heights.reduce((sum, h) => sum + h, 0) : heights[0]!) + GAP * (all.length - 1))
      let under = 0
      lying.current = new Map(
        all.map((node, at) => {
          const front = open || at === 0
          const y = open ? -(under + GAP * at) : -GAP * at
          const height = front ? heights[at]! : heights[0]!
          under += heights[at]!
          node.style.setProperty('--y', `${y}px`)
          node.style.setProperty('--scale', String(front ? 1 : 1 - SHRINK * at))
          node.style.height = `${height}px`
          node.style.zIndex = String(all.length - at)
          node.toggleAttribute('data-behind', !front)
          node.toggleAttribute('data-open', open)
          return [ids.split(',')[at]!, { node, y, height }]
        }),
      )
    }
    const was = lying.current
    place()
    for (const [id, one] of was) if (!one.node.isConnected && !lying.current.has(id)) leave(stack, one)
    // A turn of a phone or a late font: another height.
    if (!ids) return
    const sizes = new ResizeObserver(place)
    const watch = () => {
      sizes.disconnect()
      for (const body of bodies()) sizes.observe(body)
      for (const bar of document.querySelectorAll('[data-bottom-bar]')) sizes.observe(bar)
    }
    watch()
    // A notice can outlive the view that sent it. Only follow the bars while something is showing.
    const hasBar = (node: Node) => node instanceof Element && (node.matches('[data-bottom-bar]') || node.querySelector('[data-bottom-bar]'))
    const changes = new MutationObserver((records) => {
      if (!records.some((change) => change.type === 'attributes' || [...change.addedNodes, ...change.removedNodes].some(hasBar))) return
      watch()
      place()
    })
    changes.observe(document.body, { subtree: true, childList: true, attributeFilter: ['inert'] })
    window.addEventListener('resize', place)
    return () => {
      sizes.disconnect()
      changes.disconnect()
      window.removeEventListener('resize', place)
    }
  }, [ids, open])

  useEffect(() => {
    const blur = () => setAway((now) => ({ ...now, blurred: true }))
    const focus = () => setAway((now) => ({ ...now, blurred: false }))
    const seen = () => setAway((now) => ({ ...now, hidden: document.hidden }))
    // F8, and Sonner's Alt+T.
    const reach = (event: KeyboardEvent) => {
      if (event.key !== 'F8' && !(event.altKey && !event.ctrlKey && !event.metaKey && event.code === 'KeyT')) return
      if (!list.current?.childElementCount) return
      event.preventDefault()
      list.current.focus()
    }
    window.addEventListener('blur', blur)
    window.addEventListener('focus', focus)
    document.addEventListener('visibilitychange', seen)
    document.addEventListener('keydown', reach)
    return () => {
      window.removeEventListener('blur', blur)
      window.removeEventListener('focus', focus)
      document.removeEventListener('visibilitychange', seen)
      document.removeEventListener('keydown', reach)
    }
  }, [])

  /** Where the focus goes when the person is done with the notices. */
  const giveBack = () => (before.current?.isConnected ? before.current.focus() : (document.activeElement as HTMLElement | null)?.blur())
  const dismiss = useRef(onDismiss)
  const close = useCallback((id: number) => dismiss.current(id), [])
  useLayoutEffect(() => {
    dismiss.current = (id: number) => {
      // Its button goes with it. The focus stays on the notices while there are more.
      if (list.current?.contains(document.activeElement) && document.activeElement !== list.current) {
        if (items.length > 1) list.current.focus()
        else giveBack()
      }
      onDismiss(id)
    }
  })

  const escape = (event: ReactKeyboardEvent) => {
    if (event.key !== 'Escape') return
    event.preventDefault()
    setHere({ pointer: false, focus: false })
    giveBack()
  }

  return (
    // A press on a notice is not a press beside the menu or the dialog that is open.
    <Branch
      role="region"
      aria-label="Notifications (F8)"
      data-radix-aria-hidden-exclude=""
      onMouseMove={() => here.pointer || setHere((now) => ({ ...now, pointer: true }))}
      onMouseLeave={() => setHere((now) => ({ ...now, pointer: false }))}
      onFocus={(event) => {
        if (event.relatedTarget instanceof HTMLElement && !event.currentTarget.contains(event.relatedTarget)) before.current = event.relatedTarget
        setHere((now) => ({ ...now, focus: true }))
      }}
      onBlur={(event) => event.currentTarget.contains(event.relatedTarget) || setHere((now) => ({ ...now, focus: false }))}
      onKeyDown={escape}
    >
      {/* No size of its own: what is beside a notice takes its presses itself. */}
      <ol
        ref={list}
        tabIndex={-1}
        aria-live="polite"
        aria-relevant="additions"
        className="pointer-events-none fixed right-6 bottom-[max(--spacing(6),var(--above-actions,0px))] z-100 h-0 w-89 outline-none max-sm:right-4 max-sm:bottom-[max(16px,env(safe-area-inset-bottom),var(--above-actions,0px))] max-sm:left-4 max-sm:w-auto"
      >
        {shown.map((t) => (
          <Toast key={t.id} item={t} paused={open || away.blurred || away.hidden} onDismiss={close} />
        ))}
      </ol>
    </Branch>
  )
}
