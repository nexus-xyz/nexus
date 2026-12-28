import { Component, type PointerEvent, type RefObject, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Branch } from '@radix-ui/react-dismissable-layer'
import { X } from 'lucide-react'
import { Icon } from './Icon'
import { cn } from '@/lib/cn'
import { type Places, placesOf, settle } from './motion'

// Short notices at the bottom right. `<Toaster>` sits once in app/, over models/notices.
//
// Not Radix's toast: to Radix each notice is the top layer, so one that came up over an open menu or dialog took its
// Escape. The menu stayed, and the next words the person typed went to it. Escape is a notice's own only from inside it.

/** How long a notice stays, in ms. It waits while the person is on the notices, or in another window. */
const LASTS = 5000
/** Dragged this far to the right, it is gone. */
const AWAY = 50

export type ToastTone = 'neutral' | 'success' | 'error'
export interface ToastItem {
  id: number
  title: string
  description?: string
  tone: ToastTone
  /** No time limit. */
  stays?: boolean
  action?: { label: string; run(): void }
}

const dot: Record<ToastTone, string> = { neutral: 'bg-info', success: 'bg-success', error: 'bg-destructive' }

/** How far up a notice goes, to stay off a bar in use at the bottom (`data-bottom-bar`): the message box, the commit field. */
function clearance() {
  const column = window.innerWidth - 336
  const tops = [...document.querySelectorAll('[data-bottom-bar]')].map((bar) => bar.getBoundingClientRect()).filter((box) => box.height && box.right > column && box.bottom > window.innerHeight - 96)
  return tops.length ? window.innerHeight - Math.min(...tops.map((box) => box.top)) + 8 : undefined
}

/** The others move up or down when one comes or goes. */
class Stack extends Component<{ list: RefObject<HTMLElement | null>; ids: string }> {
  override getSnapshotBeforeUpdate(before: { ids: string }): Places | null {
    return before.ids !== this.props.ids && this.props.list.current ? placesOf(this.props.list.current, true) : null
  }
  override componentDidUpdate(_: unknown, __: unknown, places: Places | null) {
    if (places && this.props.list.current) settle(this.props.list.current, places, { fixed: true })
  }
  override render() {
    return null
  }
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

  const start = useRef<number | undefined>(undefined)
  const drag = (event: PointerEvent<HTMLLIElement>) => {
    if (start.current === undefined) return
    const node = event.currentTarget
    const by = Math.max(0, event.clientX - start.current)
    // A press on a button that shakes a little is still a press.
    if (node.dataset.swipe !== 'move') {
      if (by < 6) return
      node.setPointerCapture(event.pointerId)
      node.dataset.swipe = 'move'
    }
    node.style.translate = `${by}px 0`
  }
  const drop = (event: PointerEvent<HTMLLIElement>) => {
    const node = event.currentTarget
    const far = event.type === 'pointerup' && node.dataset.swipe === 'move' && event.clientX - (start.current ?? event.clientX) > AWAY
    start.current = undefined
    if (far) return onDismiss(t.id)
    delete node.dataset.swipe
    node.style.translate = ''
  }

  const button = 'transition-state shrink-0 rounded-sm hover:bg-hover'
  return (
    <li
      onKeyDown={(event) => {
        if (event.key !== 'Escape') return
        event.preventDefault()
        onDismiss(t.id)
      }}
      onPointerDown={(event) => void (event.button === 0 && (start.current = event.clientX))}
      onPointerMove={drag}
      onPointerUp={drop}
      onPointerCancel={drop}
      className="toast animate-arrive flex w-80 touch-none items-start gap-3 rounded-md bg-lid p-3 shadow-pop ring-1 ring-ring-menu select-none"
    >
      <span className={cn('mt-1.5 size-2 shrink-0 rounded-full', dot[t.tone])} />
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <div className="line-clamp-2 text-sm font-medium break-words text-foreground">{t.title}</div>
        {t.description && <div className="line-clamp-4 text-sm break-words whitespace-pre-line text-muted-foreground">{t.description}</div>}
      </div>
      {t.action && (
        <button
          type="button"
          onClick={() => {
            t.action!.run()
            onDismiss(t.id)
          }}
          className={cn(button, 'px-1.5 text-sm font-medium text-foreground')}
        >
          {t.action.label}
        </button>
      )}
      <button type="button" aria-label="Dismiss" onClick={() => onDismiss(t.id)} className={cn(button, '-m-[3px] rounded-control border-[3px] border-transparent bg-clip-padding p-0.5 text-icon')}>
        <Icon icon={X} size={14} />
      </button>
    </li>
  )
}

export function Toaster({ items, onDismiss }: { items: readonly ToastItem[]; onDismiss(id: number): void }) {
  const list = useRef<HTMLOListElement>(null)
  useLayoutEffect(() => {
    const place = () => {
      const bottom = items.length ? clearance() : undefined
      if (list.current) list.current.style.bottom = bottom ? `${bottom}px` : ''
    }
    place()
    // A notice outlives the view it came over: the bar under it can come or grow afterwards.
    if (!items.length) return
    const again = setInterval(place, 500)
    return () => clearInterval(again)
  }, [items])

  const [here, setHere] = useState({ pointer: false, focus: false })
  const [away, setAway] = useState(false)
  useEffect(() => {
    const blur = () => setAway(true)
    const focus = () => setAway(false)
    const reach = (event: KeyboardEvent) => void (event.key === 'F8' && list.current?.focus())
    window.addEventListener('blur', blur)
    window.addEventListener('focus', focus)
    document.addEventListener('keydown', reach)
    return () => {
      window.removeEventListener('blur', blur)
      window.removeEventListener('focus', focus)
      document.removeEventListener('keydown', reach)
    }
  }, [])
  // The one under the pointer or with the focus may be the last one, and then nothing says that they left.
  if (!items.length && (here.pointer || here.focus)) setHere({ pointer: false, focus: false })
  // A screen reader says what comes into a list that is there already: the first notice comes with the list.
  const [there, setThere] = useState(false)
  useEffect(() => {
    const next = setTimeout(() => setThere(true))
    return () => clearTimeout(next)
  }, [])
  return (
    // A press on a notice is not a press beside the menu or the dialog that is open.
    <Branch
      role="region"
      aria-label="Notifications (F8)"
      data-radix-aria-hidden-exclude=""
      onPointerMove={() => here.pointer || setHere({ ...here, pointer: true })}
      onPointerLeave={() => setHere({ ...here, pointer: false })}
      onFocus={() => setHere({ ...here, focus: true })}
      onBlur={(event) => event.currentTarget.contains(event.relatedTarget) || setHere({ ...here, focus: false })}
    >
      <Stack list={list} ids={items.map((one) => one.id).join()} />
      {/* Over a sheet and a dialog, which would hide it. */}
      <ol ref={list} tabIndex={-1} aria-live="polite" aria-relevant="additions" className="pointer-events-auto fixed right-4 bottom-4 z-60 flex flex-col gap-2 outline-none">
        {(there ? items : []).map((t) => (
          <Toast key={t.id} item={t} paused={away || here.pointer || here.focus} onDismiss={onDismiss} />
        ))}
      </ol>
    </Branch>
  )
}
