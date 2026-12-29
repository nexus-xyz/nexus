import type { PdfCacheEntry } from '@shared/contract/app'
import { call } from '@/services/platform'
import type { PageTheme } from './theme'

export const SLOW_PAGE_MS = 50
const BUCKETS = 8
const PNG_LIMIT = 1_500_000
const JPEG_QUALITY = 0.92
const VERSION = 1

export function partOf(page: number, scale: number, theme: PageTheme) {
  return `page-${page}-${Math.round(scale * BUCKETS) / BUCKETS}-${theme}` as const
}

export async function encode(canvas: HTMLCanvasElement | OffscreenCanvas) {
  const blob = (type: string, quality?: number) => 'convertToBlob' in canvas
    ? canvas.convertToBlob({ type, quality })
    : new Promise<Blob>((resolve, reject) => canvas.toBlob((value) => value ? resolve(value) : reject(new Error('Page encoding failed')), type, quality))
  const png = await blob('image/png')
  const image = png.size > PNG_LIMIT ? await blob('image/jpeg', JPEG_QUALITY) : png
  return new Uint8Array(await image.arrayBuffer())
}

export function decode(bytes: Uint8Array) {
  return createImageBitmap(new Blob([bytes.slice()]))
}

interface View {
  id: number
  div: HTMLElement
  canvas?: HTMLCanvasElement
}
interface Paper {
  theme: PageTheme
  scale: number
}
interface Draw {
  start: number
  entry: PdfCacheEntry
  current(): boolean
  shown?: boolean
}

/** pdf.js can clone the canvas mid-draw. Track the view and let its reset remove the stand-in. */
export class SlowPages {
  private key?: string
  private readonly draws = new WeakMap<View, Draw>()
  private readonly misses = new Set<string>()

  constructor(key: Promise<string>, private signal: AbortSignal, private paper: () => Paper) {
    void key.then((value) => { this.key = value }, () => {})
  }

  start(view: View) {
    if (!this.key || this.signal.aborted) return
    const { scale, theme } = this.paper()
    const part = partOf(view.id, scale, theme)
    const draw: Draw = {
      start: performance.now(),
      entry: { key: this.key, part, version: VERSION },
      current: () => !this.signal.aborted && !!view.canvas && this.paper().scale === scale && this.paper().theme === theme,
    }
    this.draws.set(view, draw)
    if (!this.misses.has(part)) void this.show(view, draw).catch(() => {
      this.misses.delete(part)
    })
  }

  private async show(view: View, draw: Draw) {
    // A late miss must not undo a successful write from the same draw.
    this.misses.add(draw.entry.part)
    const bytes = await call('app.pdf.cacheGet', draw.entry)
    if (!bytes) return
    this.misses.delete(draw.entry.part)
    if (!draw.current() || this.draws.get(view) !== draw) return
    const bitmap = await decode(bytes)
    try {
      const canvas = view.canvas
      if (!canvas || !draw.current() || this.draws.get(view) !== draw || bitmap.width !== canvas.width || bitmap.height !== canvas.height) return
      const preview = document.createElement('canvas')
      preview.width = bitmap.width
      preview.height = bitmap.height
      preview.dataset.standin = ''
      // Hide partial frames only while the stand-in is present, even if pdf.js resets the page.
      preview.className = 'absolute inset-0 size-full pointer-events-none [&~.canvasWrapper>canvas]:invisible'
      const context = preview.getContext('bitmaprenderer')
      if (!context) return
      context.transferFromImageBitmap(bitmap)
      view.div.prepend(preview)
      draw.shown = true
    } finally {
      bitmap.close()
    }
  }

  finish(view: View, canvas: HTMLCanvasElement, skip: boolean) {
    const draw = this.draws.get(view)
    if (!draw) return
    this.draws.delete(view)
    if (draw.shown) {
      view.div.querySelector('[data-standin]')?.remove()
      return
    }
    if (skip || !draw.current() || performance.now() - draw.start <= SLOW_PAGE_MS) return
    // Book paints the paper synchronously before this idle callback runs.
    requestIdleCallback(() => {
      if (!draw.current() || view.canvas !== canvas || !canvas.width || !canvas.height) return
      void encode(canvas).then(async (bytes) => {
        if (!draw.current() || view.canvas !== canvas) return
        await call('app.pdf.cachePut', { ...draw.entry, bytes })
        this.misses.delete(draw.entry.part)
      }).catch(() => {})
    })
  }
}
