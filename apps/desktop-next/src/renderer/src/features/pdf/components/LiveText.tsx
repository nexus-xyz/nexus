import { useLayoutEffect, useRef } from 'react'
import { cn } from '@/lib/cn'
import { useSharp } from '@/lib/useSharp'

/** What each canvas was last made for. */
const made = new WeakMap<HTMLCanvasElement, string>()

/** The words as the element's own style has them, in its middle. */
function draw(canvas: HTMLCanvasElement, text: string, sharp: number) {
  const { clientWidth: width, clientHeight: height } = canvas
  const pen = canvas.getContext('2d', { willReadFrequently: true })
  if (!pen || !width || !height) return
  const look = getComputedStyle(canvas)
  const font = `${look.fontWeight} ${look.fontSize} ${look.fontFamily}`
  const spacing = look.letterSpacing === 'normal' ? '0px' : look.letterSpacing
  const all = [width, height, sharp, font, spacing].join()
  // A new size empties the canvas and its settings: only when something is new.
  if (made.get(canvas) !== all) {
    made.set(canvas, all)
    canvas.width = Math.round(width * sharp)
    canvas.height = Math.round(height * sharp)
    pen.scale(sharp, sharp)
    pen.font = font
    pen.letterSpacing = spacing
  } else pen.clearRect(0, 0, width, height)
  pen.fillStyle = look.color
  const { width: wide, fontBoundingBoxAscent, fontBoundingBoxDescent } = pen.measureText(text)
  // In whole pixels, as the browser has its own lines.
  const [up, down] = [Math.round(fontBoundingBoxAscent), Math.round(fontBoundingBoxDescent)]
  pen.fillText(text, look.textAlign === 'center' ? (width - wide) / 2 : 0, Math.floor((height - up - down) / 2) + up)
  if (wide <= width + 1) return
  // Cut words fade out, as with .fade-end. That one has the graphics card draw again whatever is under it.
  const cut = pen.createLinearGradient(width - 24, 0, width, 0)
  cut.addColorStop(0, 'transparent')
  cut.addColorStop(1, '#000')
  pen.globalCompositeOperation = 'destination-out'
  pen.fillStyle = cut
  pen.fillRect(width - 24, 0, 24, height)
  pen.globalCompositeOperation = 'source-over'
}

/**
 * Words that change while pages fly by, over what says them to a screen reader. The CPU draws them: once the graphics card
 * draws a letter it holds 190 MB more, for as long as anything moves (pages.css).
 */
export function LiveText({ text, className }: { text: string; className?: string }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const now = useRef(() => {})
  const sharp = useSharp()
  useLayoutEffect(() => {
    now.current = () => canvas.current && draw(canvas.current, text, sharp)
    now.current()
  }, [text, sharp])
  useLayoutEffect(() => {
    const again = () => now.current()
    const theme = new MutationObserver(again)
    theme.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme', 'style'] })
    const size = new ResizeObserver(again)
    size.observe(canvas.current!)
    const colours = matchMedia('(prefers-color-scheme: dark)')
    colours.addEventListener('change', again)
    void document.fonts.ready.then(() => canvas.current && (made.delete(canvas.current), again()))
    return () => {
      theme.disconnect()
      size.disconnect()
      colours.removeEventListener('change', again)
    }
  }, [])
  return <canvas ref={canvas} aria-hidden className={cn('pointer-events-none absolute inset-0 size-full will-change-transform', className)} />
}
