import { useLayoutEffect, useRef } from 'react'
import { cn } from '@/lib/cn'

/**
 * The fill behind the picked one of a row of tabs or a list, which slides to the next. Put it first in the list, which
 * needs `relative isolate`, and say with `of` which one is picked. It follows by itself: nothing draws again. `look` is its
 * corner and fill, when it is not a row's. `stays`: with none picked it waits on the last one while the pointer is in the
 * list, so the hair between two rows and a line across a menu do not make it blink.
 *   <div className="relative isolate"><Highlight of='[aria-selected="true"]' />…</div>
 */
export function Highlight({ of, look, stays, className }: { of: string; look?: string; stays?: boolean; className?: string }) {
  const mark = useRef<HTMLSpanElement>(null)
  useLayoutEffect(() => {
    const node = mark.current!
    const list = node.parentElement!
    let last: HTMLElement | null = null
    const place = () => {
      const one = [...list.querySelectorAll<HTMLElement>(of)].find((each) => !each.closest('[data-ghost]')) ?? null
      const { style } = node
      if (!one && stays && last?.isConnected && list.matches(':hover') && !list.querySelector('[data-highlighted]')) return
      if (one) {
        // Its place in the list, through any box between that has a place of its own.
        let [x, y] = [0, 0]
        for (let at: HTMLElement | null = one; at && at !== list; at = at.offsetParent as HTMLElement | null) [x, y] = [x + at.offsetLeft, y + at.offsetTop]
        // From nowhere it is just there, with its list. It slides only from one to another.
        if (!last) style.transition = 'none'
        Object.assign(style, { translate: `${x}px ${y}px`, width: `${one.offsetWidth}px`, height: `${one.offsetHeight}px`, opacity: '1' })
        if (!last) {
          void node.offsetWidth
          style.transition = ''
        }
      }
      if (!one) style.opacity = '0'
      last = one
    }
    place()
    const changed = new MutationObserver((all) => all.some((each) => each.target !== node) && place())
    changed.observe(list, { subtree: true, childList: true, attributes: true, attributeFilter: ['data-state', 'data-active', 'data-highlighted', 'aria-selected', 'aria-checked', 'aria-current', 'aria-pressed'] })
    const sized = new ResizeObserver(place)
    sized.observe(list)
    if (stays) list.addEventListener('pointerleave', place)
    return () => (changed.disconnect(), sized.disconnect(), list.removeEventListener('pointerleave', place))
  }, [of, stays])
  return <span ref={mark} aria-hidden style={{ opacity: 0 }} className={cn('highlight pointer-events-none absolute top-0 left-0 -z-1', look ?? 'rounded-control bg-selected', className)} />
}

/** The fill of a menu or a select: under the row of the pointer or the arrows, or the one whose rows are open beside it. */
export const MenuFill = () => <Highlight of='[data-highlighted]:not([role="menuitemradio"]), [aria-haspopup="menu"][data-state="open"]' stays className="highlight-quick" />
