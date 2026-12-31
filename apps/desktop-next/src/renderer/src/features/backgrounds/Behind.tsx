import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import type { Art, Strength } from './choice'
import { draw, type Drawing } from './draw'
import { useLookedAt, useReduced } from './motion'

/** The desktop app lays a veil of the page's ground over the art: this is what comes through it. */
const THROUGH: Record<Strength, number> = { faint: 0.45, normal: 0.85, bold: 1 }

/** The art thins out behind the message box: 30% in the middle of the page, all of it from an oval on. */
const OVAL = [30, 41, 65, 89, 100].map((share, at) => `color-mix(in srgb, black ${share}%, transparent) ${at * 25}%`).join(', ')

/**
 * The art, or a theme's scene in its place (`scene`, drawn by the caller with `moving`), behind the page. Both come
 * through the same veil and thin out behind the message box.
 */
export function Behind({ art, scene, strength, motion, coloured }: { art: Art | null; scene?: (moving: boolean) => ReactNode; strength: Strength; motion: boolean; coloured: boolean }) {
  // Behind all of the window, the sidebar's card too: not in the page, which slides when the sidebar goes.
  const [room] = useState(() => {
    const box = document.createElement('div')
    box.setAttribute('aria-hidden', 'true')
    box.className = 'pointer-events-none absolute inset-0 overflow-hidden'
    return box
  })
  const layer = useRef<HTMLDivElement>(null)
  const drawing = useRef<Drawing>(undefined)
  const reduced = useReduced()
  const moving = useLookedAt() && motion && !reduced
  const now = useRef(moving)
  const colourNow = useRef(coloured)

  useLayoutEffect(() => {
    const page = document.querySelector('main')
    const place = () => {
      if (!page?.offsetWidth) return
      const [x, y] = [page.offsetLeft + page.offsetWidth / 2, page.offsetTop + page.offsetHeight / 2]
      layer.current!.style.maskImage = `radial-gradient(${Math.min(1100, page.offsetWidth) / 2}px ${Math.min(760, page.offsetHeight) / 2}px at ${x}px ${y}px, ${OVAL})`
    }
    page?.parentElement?.prepend(room)
    place()
    const sizes = new ResizeObserver(place)
    if (page) sizes.observe(page)
    return () => {
      sizes.disconnect()
      room.remove()
    }
  }, [room])
  useEffect(() => {
    // The one before stays until this one is there.
    const was = drawing.current
    if (!art) {
      drawing.current = undefined
      return void was?.stop()
    }
    const one = draw(layer.current!, art, now.current, colourNow.current, () => was?.stop())
    drawing.current = one
    return () => was?.stop()
  }, [art])
  useEffect(() => () => drawing.current?.stop(), [])
  useEffect(() => {
    now.current = moving
    drawing.current?.move(moving)
  }, [moving, art])
  useEffect(() => {
    if (colourNow.current === coloured) return
    colourNow.current = coloured
    drawing.current?.colour(coloured)
  }, [coloured])

  return createPortal(
    <div ref={layer} data-moving={moving} className="absolute inset-0 text-foreground" style={{ opacity: THROUGH[strength] }}>
      {!art && scene?.(moving)}
    </div>,
    room,
  )
}
