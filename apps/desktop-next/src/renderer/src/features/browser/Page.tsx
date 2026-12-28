import { useEffect, useRef, useState } from 'react'
import { call } from '@/services/platform'

/** What the app draws over its own page: menus, dialogs, cards and notices. A website's view would lie over them. */
const OVER = 'body > :not(#root):not(script), body > :not(#root) [role], ol > li[data-state="open"]'

function covered(area: DOMRect): boolean {
  for (const element of document.querySelectorAll(OVER)) {
    const { left, right, top, bottom, width, height } = element.getBoundingClientRect()
    if (width > 1 && height > 1 && left < area.right && right > area.left && top < area.bottom && bottom > area.top) return true
  }
  return false
}

/**
 * The place a website shows in. The website is a view that main lays over this element, so nothing of the app can be
 * drawn on it: under a menu a picture takes its place.
 */
export function Page({ session, fills, shown }: { session: string; fills: boolean; shown: boolean }) {
  const box = useRef<HTMLDivElement>(null)
  const [still, setStill] = useState<string | null>(null)

  useEffect(() => {
    const element = box.current
    if (!element || !shown) return
    let last = ''
    let over = false
    let frame = 0
    let ended = false

    const place = () => {
      const { x, y, width, height } = element.getBoundingClientRect()
      const view = { width: window.innerWidth, height: window.innerHeight }
      const next = JSON.stringify([x, y, width, height, view])
      if (next === last || over) return
      last = next
      void call('app.web.place', { session, rect: { x, y, width, height }, view, fills }).catch(() => {})
    }
    const look = async () => {
      frame = 0
      const now = covered(element.getBoundingClientRect())
      if (now === over) return place()
      over = now
      if (over) {
        const picture = await call('app.web.still', { session }).catch(() => null)
        if (ended || !over) return
        setStill(picture)
        // The picture is on the screen before the page goes.
        await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)))
        if (ended || !over) return
        last = ''
        void call('app.web.place', { session, rect: null }).catch(() => {})
      } else {
        last = ''
        place()
        setTimeout(() => !ended && !over && setStill(null), 80)
      }
    }
    const soon = () => (frame ||= requestAnimationFrame(() => void look()))
    const sizes = new ResizeObserver(place)
    sizes.observe(element)
    // Menus and notices come and go in the document, and then move into place.
    const changes = new MutationObserver(soon)
    changes.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['data-state', 'style'] })
    window.addEventListener('resize', place)
    soon()
    return () => {
      ended = true
      cancelAnimationFrame(frame)
      sizes.disconnect()
      changes.disconnect()
      window.removeEventListener('resize', place)
      setStill(null)
      void call('app.web.place', { session, rect: null }).catch(() => {})
    }
  }, [session, fills, shown])

  return (
    <div ref={box} data-testid="browser-page" className="pointer-events-none absolute inset-0 overflow-hidden">
      {still && <img src={still} alt="" className="size-full object-fill" />}
    </div>
  )
}
