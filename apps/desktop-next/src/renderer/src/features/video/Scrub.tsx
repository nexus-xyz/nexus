import { useLayoutEffect, useRef, type PointerEvent, type RefObject } from 'react'
import { hit, pan, scrollbar, span, type View } from '@/models/film/geometry'
import type { Playback } from '@/models/film/playback'

interface Drag {
  id: number
  start: number
  last: number
  resume: boolean
  select: boolean
  x: number
  left: number
  raf: number
}

export function useScrub(view: View, playback: Playback, ruler: RefObject<HTMLDivElement | null>) {
  const drag = useRef<Drag>(undefined)
  useLayoutEffect(() => () => {
    if (drag.current) cancelAnimationFrame(drag.current.raf)
    drag.current = undefined
  }, [playback, view.duration, view.scale])

  const seek = (active: Drag) => {
    const frame = hit({ ...view, left: active.left }, active.x)
    if (frame === active.last) return
    active.last = frame
    playback.seek(frame, true)
    if (active.select) playback.range(span(active.start, frame))
  }
  const edge = (active: Drag, node: HTMLDivElement) => {
    active.raf = 0
    const left = pan({ ...view, left: active.left }, active.x)
    if (left === active.left) return
    active.left = node.scrollLeft = left
    seek(active)
    active.raf = requestAnimationFrame(() => edge(active, node))
  }
  const move = (event: PointerEvent<HTMLDivElement>) => {
    const active = drag.current
    if (active?.id !== event.pointerId) return
    const node = event.currentTarget
    active.x = event.clientX - node.getBoundingClientRect().left
    seek(active)
    if (!active.raf) active.raf = requestAnimationFrame(() => edge(active, node))
  }
  const start = (event: PointerEvent<HTMLDivElement>) => {
    if (drag.current || !playback.get().ready || event.button !== 0 || !event.isPrimary || (event.target as Element).closest('button')) return
    ruler.current?.focus({ preventScroll: true })
    // Keep double-clicks on a scene name even when the pointer travels outside the strip.
    const capture = (event.target as Element).closest('[data-scene]') ?? event.currentTarget
    capture.setPointerCapture(event.pointerId)
    const x = event.clientX - event.currentTarget.getBoundingClientRect().left
    drag.current = { id: event.pointerId, start: hit(view, x), last: -1, resume: playback.get().playing, select: event.shiftKey, x, left: view.left, raf: 0 }
    playback.play(false)
    const active = drag.current
    const node = event.currentTarget
    seek(active)
    active.raf = requestAnimationFrame(() => edge(active, node))
  }
  const finish = (event: PointerEvent<HTMLDivElement>) => {
    const active = drag.current
    if (active?.id !== event.pointerId) return
    if (event.type === 'pointerup') move(event)
    cancelAnimationFrame(active.raf)
    drag.current = undefined
    playback.seek(active.last)
    if (active.resume && !active.select) playback.play(true)
  }
  return { onPointerDown: start, onPointerMove: move, onPointerUp: finish, onLostPointerCapture: finish, onPointerCancel: finish }
}

export function Thumb({ view, scroll }: { view: View; scroll: RefObject<HTMLDivElement | null> }) {
  const drag = useRef<{ x: number; move(by: number): number }>(undefined)
  if (view.scale * view.duration <= view.width + 0.5) return null
  const { size, offset, move } = scrollbar(view)
  return (
    <div aria-hidden className="absolute inset-x-3 bottom-0 h-3">
      <div className="absolute inset-y-0 flex touch-none items-center" style={{ width: size, left: offset }}
        onPointerDown={(event) => {
          if (event.button || !event.isPrimary) return
          event.currentTarget.setPointerCapture(event.pointerId)
          drag.current = { x: event.clientX, move }
        }}
        onPointerMove={(event) => {
          if (drag.current && event.currentTarget.hasPointerCapture(event.pointerId)) {
            scroll.current?.scrollTo({ left: drag.current.move(event.clientX - drag.current.x) })
          }
        }}
        onLostPointerCapture={() => { drag.current = undefined }}>
        <div className="h-1 w-full rounded-full bg-track" />
      </div>
    </div>
  )
}
