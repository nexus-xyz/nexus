import type { PdfHead } from '@/models/workbench/files'

const READ_AHEAD = 8
const KEEP_MS = 10_000

type Block = PromiseWithResolvers<Uint8Array> & { timer?: ReturnType<typeof setTimeout> }

/** Each open owns its queue. Only the first block lives in the file query. */
export class PdfSource {
  private blocks = new Map<number, Block>()
  private wanted = new Set<number>()
  private ahead = new Set<number>()
  private active = 0
  private stopped?: Error
  private listeners = new Set<(error: Error) => void>()

  readonly size: number
  readonly sha256: string
  readonly mediaType?: string
  private file?: PdfHead

  constructor(file: PdfHead) {
    this.file = file
    this.size = file.size
    this.sha256 = file.sha256
    this.mediaType = file.mediaType
  }
  get head() { return this.file?.bytes ?? new Uint8Array() }

  /** A closing reader may still need the file's identity after its own queue stops. */
  independent() {
    const { file, stopped } = this
    return () => {
      if (!file) throw stopped ?? new Error('PDF closed')
      return new PdfSource(file)
    }
  }

  onError(listener: (error: Error) => void) {
    if (this.stopped) listener(this.stopped)
    else this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  close(error = new Error('PDF closed')) {
    if (this.stopped) return
    this.stopped = error
    this.file = undefined
    for (const block of this.blocks.values()) {
      clearTimeout(block.timer)
      block.reject(error)
    }
    this.blocks.clear()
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
      clearTimeout(block.timer)
      if (!this.stopped) block.timer = setTimeout(() => this.blocks.delete(offset), KEEP_MS)
      return bytes
    })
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
