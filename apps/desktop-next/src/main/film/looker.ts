import { BrowserWindow, type NativeImage } from 'electron'
import type { Rect } from '@shared/contract'
import type { FilmBuilt } from '@shared/film/messages'
import { keyOf } from './allow'
import type { Pictures } from './cache'
import { crop, grid, partsOf } from './draw'
import { Page } from './page'
import { partition, type Files } from './partition'
import { Queue } from './queue'

type Grid = NonNullable<ReturnType<typeof grid>>

export class Looker {
  #queue = new Queue()
  #window?: BrowserWindow
  #page?: Page
  #idle?: NodeJS.Timeout
  #last = 0

  constructor(private readonly files: Files, private readonly cache: Pick<Pictures, 'get' | 'put'>) {}

  take(owner: object, built: FilmBuilt, frames: number[], width: number, purpose: 'look' | 'sheet' | 'thumbnail', area?: Rect | null, files = this.files) {
    const layout = grid(built, frames, width, purpose === 'sheet')
    if (!layout) return Promise.resolve(null)
    const key = keyOf(this.files.cache, built.composition, built.revision, layout, area ?? null)
    return this.#queue.add(owner, purpose !== 'thumbnail', async (signal) => {
      // Kept assets may differ even if the code has the same revision.
      const cached = files.kept ? null : await this.cache.get(key).catch(() => null)
      if (signal.aborted || cached) return cached
      clearTimeout(this.#idle)
      const bounded = new AbortController()
      const stop = () => {
        bounded.abort()
        this.#drop()
      }
      const timer = setTimeout(stop, 6_000)
      signal.addEventListener('abort', stop, { once: true })
      try {
        const data = await Promise.race([
          this.#take(files, built, layout, bounded.signal, area),
          new Promise<null>((done) => bounded.signal.addEventListener('abort', () => done(null), { once: true })),
        ])
        if (!data || bounded.signal.aborted) this.#drop()
        else if (!files.kept) void this.cache.put(key, data)
        return data
      } finally {
        clearTimeout(timer)
        signal.removeEventListener('abort', stop)
        if (this.#window) this.#idle = setTimeout(() => this.#drop(), 30_000)
      }
    })
  }

  async #take(files: Files, built: FilmBuilt, layout: Grid, signal: AbortSignal, area?: Rect | null) {
    const { size, ...sheet } = layout
    if (!this.#page?.accepts(built, files)) {
      this.#drop()
      const own = partition(files, built)
      const win = new BrowserWindow({
        ...size, show: false, useContentSize: true, frame: false,
        webPreferences: { ...own.preferences, offscreen: true, backgroundThrottling: false },
      })
      this.#window = win
      win.webContents.setAudioMuted(true)
      win.webContents.setFrameRate(60)
      this.#page = new Page(win.webContents, own, built, { say() {}, clock() {}, crashed: () => this.#drop() })
    } else this.#window!.setContentSize(size.width, size.height)
    const page = this.#page
    page.own.select(built, files)
    const drawn = await page.draw({ kind: 'sheet', parts: partsOf(built), id: ++this.#last, ...sheet }, signal)
    if (signal.aborted || drawn?.kind !== 'drawn' || drawn.width !== size.width || drawn.height !== size.height) return null
    const image = await page.contents.capturePage({ x: 0, y: 0, ...size })
    if (signal.aborted || page !== this.#page || image.isEmpty()) return null
    return jpeg(image, size, area)
  }

  #drop() {
    clearTimeout(this.#idle)
    this.#page?.close()
    this.#page = undefined
    if (this.#window && !this.#window.isDestroyed()) this.#window.destroy()
    this.#window = undefined
  }

  cancel(owner: object) {
    this.#queue.cancel(owner)
  }

  close() {
    this.#queue.close()
    this.#drop()
  }
}

function jpeg(image: NativeImage, { width, height }: Grid['size'], area?: Rect | null) {
  const size = image.getSize()
  if (size.width !== width || size.height !== height) return null
  const box = area && crop(area, width, height)
  if (area && !box) return null
  const picture = box ? image.crop(box) : image
  const data = picture.toJPEG(88)
  return data.length && data.length <= 8_000_000 ? data : null
}
