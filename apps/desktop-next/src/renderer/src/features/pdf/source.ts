import type { PdfHead } from '@/models/workbench/files'

const READ_AHEAD = 8
/** The most that stays in memory while the file is open. The longest unused goes first. */
const KEEP_BYTES = 128 * 1024 ** 2

type Block = PromiseWithResolvers<Uint8Array> & { size?: number }

/** Each open owns its queue. Only the first block lives in the file query. */
export class PdfSource {
  private blocks = new Map<number, Block>()
  private wanted = new Set<number>()
  private ahead = new Set<number>()
  private active = 0
  private kept = 0
  private stopped?: Error
  private listeners = new Set<(error: Error) => void>()

  readonly size: number
  readonly sha256: string
  readonly mediaType?: string
  private file?: PdfHead

  constructor(file: PdfHead, private readonly most = KEEP_BYTES) {
    this.file = file
    this.size = file.size
    this.sha256 = file.sha256
    this.mediaType = file.mediaType
  }
  get head() { return this.file?.bytes ?? new Uint8Array() }

  onError(listener: (error: Error) => void) {
    if (this.stopped) listener(this.stopped)
    else this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  close(error = new Error('PDF closed')) {
    if (this.stopped) return
    this.stopped = error
    this.file = undefined
    for (const block of this.blocks.values()) block.reject(error)
    this.blocks.clear()
    this.kept = 0
    this.wanted.clear()
    this.ahead.clear()
    for (const listener of this.listeners) listener(error)
    this.listeners.clear()
  }

  private pump() {
    while (this.file && this.active < READ_AHEAD) {
      const queue = this.wanted.size ? this.wanted : this.ahead
      const offset = queue.values().next().value
      if (offset === undefined) return
      queue.delete(offset)
      const block = this.blocks.get(offset)!
      this.active++
      void this.file.block(offset).then(block.resolve, (error) => this.close(error)).finally(() => {
        this.active--
        this.pump()
      })
    }
  }

  private part(offset: number, urgent: boolean) {
    if (!offset) return Promise.resolve(this.head)
    let block = this.blocks.get(offset)
    if (!block) {
      block = Promise.withResolvers<Uint8Array>()
      this.blocks.set(offset, block)
      this.ahead.add(offset)
    }
    if (urgent && this.ahead.delete(offset)) this.wanted.add(offset)
    this.pump()
    return block.promise.then((bytes) => {
      if (!this.stopped) this.keep(offset, block, bytes.length)
      return bytes
    })
  }

  private keep(offset: number, block: Block, size: number) {
    if (this.blocks.get(offset) !== block) return
    this.kept += size - (block.size ?? 0)
    block.size = size
    // The last one used is the last one of the map.
    this.blocks.delete(offset)
    this.blocks.set(offset, block)
    for (const [at, old] of this.blocks) {
      if (this.kept <= this.most) return
      if (old.size === undefined || old === block) continue
      this.blocks.delete(at)
      this.kept -= old.size
    }
  }

  /** Reads the rest ahead, after everything that somebody waits for: the next page then waits for no answer of the engine. */
  fill() {
    if (this.stopped || this.size > this.most) return
    for (let at = 0; at < this.size; at += this.file!.width) this.part(at, false).catch(() => {})
  }

  async read(begin: number, end: number, urgent = true) {
    if (this.stopped) throw this.stopped
    if (!Number.isSafeInteger(begin) || !Number.isSafeInteger(end) || begin < 0 || end < begin || end > this.size) {
      throw new RangeError('Invalid PDF range')
    }
    const result = new Uint8Array(end - begin)
    if (begin === end) return result
    const width = this.file!.width
    const parts = []
    for (let at = begin - begin % width; at < end; at += width) {
      parts.push(this.part(at, urgent).then((bytes) => {
        result.set(bytes.subarray(Math.max(0, begin - at), end - at), Math.max(0, at - begin))
      }))
    }
    await Promise.all(parts)
    if (this.stopped) throw this.stopped
    return result
  }

  whole() { return this.read(0, this.size, false) }
}

export function bytesSource(bytes: Uint8Array) {
  return new PdfSource({ bytes, size: bytes.length, sha256: '', width: bytes.length || 1, cut: false, block: async () => bytes })
}
