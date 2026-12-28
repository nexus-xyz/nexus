import { useEffect, useRef, useState } from 'react'
import { useStore } from 'zustand'
import type { Book } from '../book'
import { pageName } from '../read/labels'
import type { Spot } from '../read/outline'
import { band, middleCut } from '../read/preview'

const REST = 400
const LEAVE = 200
const WIDTH = 420
const MARGIN = 8
const GAP = 6
const FOOT = 24

interface Shown {
  /** The link, in pixels of the view. */
  link: { left: number; top: number; bottom: number }
  to: { url: string } | { to: Spot }
}

/** What the link under the pointer goes to: a part of that page, or the address. */
export function useLinkPreview(book: Book | undefined) {
  const [shown, setShown] = useState<Shown>()
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined)
  const over = useRef<Element>(undefined)
  const close = () => {
    clearTimeout(timer.current)
    over.current = undefined
    setShown(undefined)
  }
  useEffect(() => () => clearTimeout(timer.current), [])
  const onPointerOver = (event: React.PointerEvent) => {
    const link = event.buttons ? undefined : ((event.target as Element).closest?.('.annotationLayer a') ?? undefined)
    if (link === over.current) return
    over.current = link
    clearTimeout(timer.current)
    if (!link || !book) return void (timer.current = setTimeout(close, LEAVE))
    timer.current = setTimeout(() => {
      void book.linkAt(link).then((to) => {
        if (over.current !== link || !to) return
        const view = book.host.getBoundingClientRect()
        const box = link.getBoundingClientRect()
        setShown({ to, link: { left: box.left - view.left, top: box.top - view.top, bottom: box.bottom - view.top } })
      }, () => {})
    }, shown ? 0 : REST)
  }
  // Into the panel itself: it stays.
  const hold = () => clearTimeout(timer.current)
  const leave = () => {
    clearTimeout(timer.current)
    over.current = undefined
    timer.current = setTimeout(close, LEAVE)
  }
  return { shown, close, onPointerOver, onPointerLeave: leave, card: shown && book && <Preview book={book} shown={shown} onPointerEnter={hold} onPointerLeave={leave} onPress={close} /> }
}

function Preview({ book, shown: { link, to }, onPress, ...pointer }: { book: Book; shown: Shown; onPress(): void; onPointerEnter(): void; onPointerLeave(): void }) {
  const { labels } = useStore(book.store)
  const canvas = useRef<HTMLCanvasElement>(null)
  const [size, setSize] = useState<{ width: number; height: number }>()
  const view = { width: book.host.clientWidth, height: book.host.clientHeight }
  const spot = 'to' in to ? to.to : undefined
  useEffect(() => {
    if (!spot) return
    const off = new AbortController()
    void (async () => {
      const text = await book.text(spot.page)
      const part = band(text, spot.down > 0 ? spot.down * text.height : undefined)
      // The taller side of the link, so that it covers none of the link's line.
      const side = Math.max(view.height - MARGIN - link.bottom - GAP, link.top - GAP - MARGIN)
      const room = (side >= 160 ? side : view.height - 2 * MARGIN) - FOOT
      const scale = Math.min((Math.min(WIDTH, view.width - 2 * MARGIN) - 2) / (part[2] - part[0]), room / (part[3] - part[1]))
      if (off.signal.aborted || !canvas.current || scale <= 0) return
      await book.draw(spot.page, part, scale, canvas.current, off.signal)
      if (!off.signal.aborted) setSize({ width: (part[2] - part[0]) * scale, height: (part[3] - part[1]) * scale })
    })().catch(() => {})
    return () => off.abort()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [book, spot])

  if (!spot)
    return (
      <div role="tooltip" {...pointer} className="animate-pop absolute z-20 max-w-80 rounded-control bg-lid px-2.5 py-1.5 text-xs break-all text-muted-foreground shadow-pop ring-1 ring-ring-menu" style={{ left: Math.max(Math.min(link.left, view.width - 320 - MARGIN), MARGIN), ...(link.bottom + 60 < view.height ? { top: link.bottom + GAP } : { bottom: view.height - link.top + GAP }) }}>
        {'url' in to && middleCut(to.url.replace(/^mailto:/, ''), 120)}
      </div>
    )
  const height = (size?.height ?? 0) + FOOT
  const below = link.bottom + GAP + height <= view.height - MARGIN || link.top - GAP - height < MARGIN
  const top = below ? Math.max(Math.min(link.bottom + GAP, view.height - MARGIN - height), MARGIN) : link.top - GAP - height
  const left = Math.max(Math.min(link.left, view.width - MARGIN - (size?.width ?? 0)), MARGIN)
  return (
    <div role="tooltip" {...pointer} onClick={() => (onPress(), book.jump(spot))} className={`absolute z-20 overflow-hidden rounded-md bg-lid shadow-pop ring-1 ring-ring-menu ${size ? 'animate-pop' : 'invisible'}`} style={{ left, top }}>
      <canvas ref={canvas} className="block bg-page" style={size} />
      <p className="flex h-6 items-center px-2 text-xs text-muted-foreground">Page {pageName(labels, spot.page)}</p>
    </div>
  )
}
