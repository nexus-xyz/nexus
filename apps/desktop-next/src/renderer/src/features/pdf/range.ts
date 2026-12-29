import { PDFDataRangeTransport } from 'pdfjs-dist'

/** As large as a block of the source: pages near one another then come with one question, not with ten. */
const RANGE_CHUNK_SIZE = 512 * 1024
/** Up to this size pdf.js reads the rest by itself, a piece at a time whenever nothing waits: a fling through the pages then finds them. */
const AHEAD_BYTES = 256 * 1024 ** 2

export interface RangeInput {
  size: number
  head: Uint8Array
  read(begin: number, end: number): Promise<Uint8Array>
}

class RangeTransport extends PDFDataRangeTransport {
  private stopped = false
  constructor(private input: RangeInput, private fail: (error: Error) => void) {
    super(input.size, new Uint8Array(input.head))
  }
  override requestDataRange(begin: number, end: number) {
    if (this.stopped) return
    void this.input.read(begin, end).then((bytes) => {
      if (!this.stopped) this.onDataRange(begin, bytes)
    }).catch((error) => {
      if (!this.stopped) this.fail(error)
    })
  }
  override abort() { this.stopped = true }
}

export function ranges(input: RangeInput, fail: (error: Error) => void) {
  return { range: new RangeTransport(input, fail), rangeChunkSize: RANGE_CHUNK_SIZE, disableAutoFetch: input.size > AHEAD_BYTES, disableStream: true }
}
