import type { Reply, Request } from './paintWorker'
import type { PageTheme } from './theme'
import { paint, pixels, putPixels } from './paint'

const PAINT_WORKER = true
// A stalled worker must not leave the page hidden.
const PAINT_TIMEOUT_MS = 5000

/** One worker per open viewer, that puts drawn pages on the theme's paper. */
export class Painter {
  private worker?: Worker
  private failed = false
  private next = 0
  private pending = new Map<number, (image?: ImageData) => void>()

  private start() {
    const worker = new Worker(new URL('./paintWorker.ts', import.meta.url), { type: 'module' })
    worker.onmessage = ({ data }: MessageEvent<Reply>) => {
      const finish = this.pending.get(data.id)
      this.pending.delete(data.id)
      finish?.(data.image)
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

  private async recolour(canvas: HTMLCanvasElement, theme: PageTheme) {
    const image = pixels(canvas)
    if (!image) return
    const worker = (this.worker ??= this.start())
    const id = ++this.next
    return new Promise<ImageData | undefined>((resolve) => {
      const timeout = setTimeout(() => this.close(), PAINT_TIMEOUT_MS)
      this.pending.set(id, (result) => {
        clearTimeout(timeout)
        resolve(result)
      })
      try {
        worker.postMessage({ id, image, theme } satisfies Request, [image.data.buffer])
      } catch {
        this.close()
      }
    })
  }

  async draw(canvas: HTMLCanvasElement, theme: PageTheme, current: () => boolean) {
    if (theme === 'light') return
    const image = PAINT_WORKER && !this.failed ? await this.recolour(canvas, theme).catch(() => undefined) : undefined
    if (!current()) return
    if (image) putPixels(canvas, image)
    else paint(canvas, theme)
  }
}
