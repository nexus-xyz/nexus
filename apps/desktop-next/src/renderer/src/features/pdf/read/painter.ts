import type { Reply, Request } from './paintWorker'
import type { PageTheme } from './theme'
import { paint, replacePage } from './themeGl'

const PAINT_WORKER = true
// A stalled worker must not leave the page hidden.
const PAINT_TIMEOUT_MS = 5000

/** One shader worker per open viewer. pdf.js draws the page and its annotations in its own renderer. */
export class Painter {
  private worker?: Worker
  private failed = false
  private next = 0
  private pending = new Map<number, (bitmap?: ImageBitmap) => void>()

  private start() {
    const worker = new Worker(new URL('./paintWorker.ts', import.meta.url), { type: 'module' })
    worker.onmessage = ({ data }: MessageEvent<Reply>) => {
      const finish = this.pending.get(data.id)
      this.pending.delete(data.id)
      if (finish) finish(data.bitmap)
      else data.bitmap?.close()
    }
    worker.onerror = worker.onmessageerror = () => this.close()
    return worker
  }

  close() {
    this.failed = true
    this.worker?.terminate()
    this.worker = undefined
    for (const finish of this.pending.values()) finish()
    this.pending.clear()
  }

  private async shade(canvas: HTMLCanvasElement, theme: PageTheme, current: () => boolean) {
    this.worker ??= this.start()
    const bitmap = await createImageBitmap(canvas)
    if (!this.worker || !current()) {
      bitmap.close()
      return
    }
    const id = ++this.next
    const worker = this.worker
    return new Promise<ImageBitmap | undefined>((resolve) => {
      const timeout = setTimeout(() => this.close(), PAINT_TIMEOUT_MS)
      this.pending.set(id, (result) => {
        clearTimeout(timeout)
        resolve(result)
      })
      try {
        worker.postMessage({ id, bitmap, theme } satisfies Request, [bitmap])
      } catch {
        bitmap.close()
        this.close()
      }
    })
  }

  async draw(canvas: HTMLCanvasElement, theme: PageTheme, current: () => boolean) {
    if (theme === 'light') return
    const bitmap = PAINT_WORKER && !this.failed ? await this.shade(canvas, theme, current).catch(() => undefined) : undefined
    try {
      if (!current()) return
      if (bitmap) replacePage(canvas, bitmap)
      else paint(canvas, theme)
    } finally {
      bitmap?.close()
    }
  }
}
