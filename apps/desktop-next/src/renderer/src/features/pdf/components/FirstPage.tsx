import { type RefObject, useLayoutEffect, useRef, useState } from 'react'
import { take } from '../prepare'

interface Props {
  path: string
  sha256: string
  file: string
  host: RefObject<HTMLDivElement | null>
}

/** Show the prepared page until Book finishes painting a visible canvas. */
export function FirstPage({ path, sha256, file, host }: Props) {
  const [bitmap, setBitmap] = useState(() => take(path, sha256, file))
  const overlay = useRef<HTMLCanvasElement>(null)
  useLayoutEffect(() => {
    const pages = host.current
    const canvas = overlay.current
    if (!bitmap || !canvas || !pages) return
    // A second layout effect in Strict Mode sees an already transferred bitmap.
    if (bitmap.width) {
      canvas.width = bitmap.width
      canvas.height = bitmap.height
      const renderer = canvas.getContext('bitmaprenderer')
      if (renderer) renderer.transferFromImageBitmap(bitmap)
      else {
        canvas.getContext('2d')?.drawImage(bitmap, 0, 0)
        bitmap.close()
      }
    }
    const done = () => {
      const bounds = pages.getBoundingClientRect()
      for (const page of pages.querySelectorAll('.page canvas[data-themed]')) {
        const box = page.getBoundingClientRect()
        if (box.bottom > bounds.top && box.top < bounds.bottom && box.right > bounds.left && box.left < bounds.right) {
          setBitmap(undefined)
          return
        }
      }
    }
    const watch = new MutationObserver(done)
    watch.observe(pages, { subtree: true, attributes: true, attributeFilter: ['data-themed'], childList: true })
    pages.addEventListener('scroll', done)
    return () => {
      watch.disconnect()
      pages.removeEventListener('scroll', done)
    }
  }, [bitmap, host])

  return bitmap && <canvas ref={overlay} aria-hidden className="pointer-events-none absolute inset-x-0 top-0 mx-auto w-full" />
}
