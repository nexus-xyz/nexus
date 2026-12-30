import type { FilmPicture } from '@shared/contract'

/** One cache per cut. Adjacent scroll positions share most of a sheet. */
export class Pictures {
  private images = new Map<number, string>()
  private pending = new Set<number>()
  private batches = 0
  private queue: number[] = []
  private visible = new Set<number>()
  private notify?: (frame: number, url: string) => void

  constructor(private load: (frames: number[]) => Promise<FilmPicture[]>) {}

  get(frame: number) { return this.images.get(frame) }

  show(frames: number[], notify: (frame: number, url: string) => void) {
    this.visible = new Set(frames)
    this.notify = notify
    this.queue = frames.filter((frame) => !this.pending.has(frame) && !this.images.has(frame))
    this.next()
    return () => {
      this.queue = []
      this.notify = undefined
    }
  }

  // Keep the page free for a new viewport even when hundreds of cuts fit in this one.
  private next() {
    while (this.queue.length && this.batches < 2) {
      const batch = this.queue.splice(0, 12)
      this.batches++
      for (const frame of batch) this.pending.add(frame)
      void this.load(batch).catch(() => []).then((photos) => {
        this.batches--
        for (const frame of batch) this.pending.delete(frame)
        for (const { frame, url } of photos) {
          if (!url || !batch.includes(frame)) continue
          this.images.set(frame, url)
          if (this.visible.has(frame)) this.notify?.(frame, url)
        }
        for (const frame of this.images.keys()) {
          if (this.images.size <= 96) break
          if (!this.visible.has(frame)) this.images.delete(frame)
        }
        this.next()
      })
    }
  }
}
