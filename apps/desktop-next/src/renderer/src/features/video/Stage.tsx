import { useEffectEvent, useLayoutEffect, useRef, useState } from 'react'
import type { Rect } from '@shared/contract'
import type { OpenFilm } from '@/models/film/store'
import { useNotices } from '@/models/notices'
import { call } from '@/services/platform'

// Radix and tooltips portal to body. Notices are the one stack inside the app.
const portals = 'body > :not(#root,script,style,link)'
const notices = '[data-radix-aria-hidden-exclude] > ol'

/** Something around the stage still slides, such as the page when the sidebar closes. No observer tells of that. */
const moving = (element: Element) => document.getAnimations().some(({ playState, effect }) =>
  playState === 'running' && effect instanceof KeyframeEffect && !!effect.target?.contains(element))

function covered(area: DOMRect) {
  for (const node of document.querySelectorAll(`${portals}, ${portals} [role], ${notices} > li`)) {
    const box = node.getBoundingClientRect()
    if (box.width > 1 && box.height > 1 && box.left < area.right && box.right > area.left && box.top < area.bottom && box.bottom > area.top) return true
  }
  return false
}

export function Stage({ film, area, onReturn }: { film: OpenFilm; area?: Rect | null; onReturn?(): void }) {
  const { session, open } = film
  const pointing = useEffectEvent(() => !!area)
  const check = useRef<() => void>(undefined)
  useLayoutEffect(() => check.current?.(), [area])
  const returned = useEffectEvent(() => onReturn?.())
  const box = useRef<HTMLDivElement>(null)
  const [still, setStill] = useState<string | null>(null)

  useLayoutEffect(() => {
    const element = box.current!
    let last = ''
    let away = false
    let frame = 0
    let hide = 0
    let clear: ReturnType<typeof setTimeout>
    let over = false
    let change = 0
    const place = (rect: DOMRect | null) => {
      const view = { width: window.innerWidth, height: window.innerHeight }
      const bounds = rect && { x: rect.x, y: rect.y, width: rect.width, height: rect.height }
      const next = JSON.stringify([bounds, view])
      if (next === last) return
      last = next
      const back = away && !!bounds
      away = !bounds
      void call('app.film.place', { session, rect: bounds, view }).then(() => {
        if (back && element.isConnected && !away) returned()
      }, () => {})
    }
    const look = () => {
      frame = 0
      if (moving(element)) soon()
      const rect = element.getBoundingClientRect()
      const hidden = document.hidden || !rect.width || !rect.height
      const now = !hidden && (pointing() || covered(rect))
      if (now === over) {
        if (!now) place(hidden ? null : rect)
        return
      }
      over = now
      const turn = ++change
      clearTimeout(clear)
      cancelAnimationFrame(hide)
      if (!over) {
        place(hidden ? null : rect)
        clear = setTimeout(() => setStill(null), 80)
        return
      }
      void call('app.film.still', { session }).catch(() => null).then((url) => {
        if (turn !== change) return
        if (url) setStill(url)
        hide = requestAnimationFrame(() => {
          hide = requestAnimationFrame(() => place(null))
        })
      })
    }
    const soon = () => { frame ||= requestAnimationFrame(look) }
    check.current = soon
    const overlays = new MutationObserver(soon)
    const watch = () => {
      overlays.disconnect()
      for (const root of document.querySelectorAll(`${portals}, ${notices}`)) {
        overlays.observe(root, { childList: true, subtree: true, attributeFilter: ['style', 'data-state'] })
      }
      soon()
    }
    const roots = new MutationObserver(watch)
    roots.observe(document.body, { childList: true })
    // The first notice mounts its portal after the store push.
    let noticeFrame = 0
    const stop = useNotices.subscribe(() => {
      cancelAnimationFrame(noticeFrame)
      noticeFrame = requestAnimationFrame(watch)
    })
    const visibility = () => {
      cancelAnimationFrame(frame)
      look()
    }
    const sizes = new ResizeObserver(soon)
    sizes.observe(element)
    sizes.observe(element.parentElement!.parentElement!)
    window.addEventListener('resize', soon)
    document.addEventListener('visibilitychange', visibility)
    watch()
    return () => {
      check.current = undefined
      cancelAnimationFrame(noticeFrame)
      change++
      stop()
      roots.disconnect()
      overlays.disconnect()
      sizes.disconnect()
      window.removeEventListener('resize', soon)
      document.removeEventListener('visibilitychange', visibility)
      clearTimeout(clear)
      cancelAnimationFrame(frame)
      cancelAnimationFrame(hide)
      place(null)
    }
  }, [session])

  return (
    <div className="relative flex min-h-16 flex-1 items-center justify-center overflow-hidden bg-ground p-0.5 [container-type:size]">
      <div role="group" tabIndex={0} aria-label={`Video preview, ${open.id}`} data-testid="video-stage" data-session={session}
        onPointerDown={(event) => event.currentTarget.focus({ preventScroll: true })} className="relative box-content overflow-hidden p-0.5 focus-visible:outline-offset-[-2px]"
        style={{ width: `min(100cqw, ${100 * open.width / open.height}cqh)`, aspectRatio: open.width / open.height }}>
        <div ref={box} data-film-place data-session={session} className="absolute inset-0.5 overflow-hidden">
          {area && <div aria-hidden className="pointer-events-none absolute z-20 border-2 border-info"
            style={{ left: `${area.x * 100}%`, top: `${area.y * 100}%`, width: `${area.width * 100}%`, height: `${area.height * 100}%` }} />}
          {still && <img src={still} alt="" className="pointer-events-none absolute inset-0 z-10 size-full object-contain" />}
        </div>
      </div>
    </div>
  )
}
