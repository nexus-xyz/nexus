import { PDFDataRangeTransport } from 'pdfjs-dist'

/** As large as a block of the source: pages near one another then come with one question, not with ten. */
const PIECE = 512 * 1024
/** The rest of a larger file is not read ahead: only what its pages need. */
const AHEAD_BYTES = 256 * 1024 ** 2

export interface RangeInput {
  size: number
  head: Uint8Array
  /** `urgent`: somebody waits for it. */
  read(begin: number, end: number, urgent?: boolean): Promise<Uint8Array>
}

class RangeTransport extends PDFDataRangeTransport {
  private stopped = false
  constructor(private input: RangeInput, private fail: (error: Error) => void, private ahead: boolean) {
    super(input.size, new Uint8Array(input.head))
  }
  override transportReady(listener: Parameters<PDFDataRangeTransport['transportReady']>[0]) {
    super.transportReady(listener)
    if (this.ahead) void this.feed()
  }
  override requestDataRange(begin: number, end: number) {
    if (this.stopped) return
    void this.input.read(begin, end).then((bytes) => {
      if (!this.stopped) this.onDataRange(begin, bytes)
    }).catch((error) => {
      if (!this.stopped) this.fail(error)
    })
  }
  /**
   * The rest in order, one piece at a time, after what somebody waits for. In order matters: pdf.js looks up each byte
   * that it reads in a list of pieces, for as long as the file is open, unless everything before it came this way. That
   * cost a third of the speed of drawing and reading text.
   */
  private async feed() {
    const { head, size } = this.input
    try {
      for (let at = head.length; at < size; at += PIECE) {
        const bytes = await this.input.read(at, Math.min(at + PIECE, size), false)
        if (this.stopped) return
        this.onDataProgressiveRead(bytes)
      }
      this.onDataProgressiveDone()
    } catch (error) {
      if (!this.stopped) this.fail(error as Error)
    }
  }
  override abort() { this.stopped = true }
}

export function ranges(input: RangeInput, fail: (error: Error) => void) {
  const ahead = input.size <= AHEAD_BYTES
  return { range: new RangeTransport(input, fail, ahead), rangeChunkSize: PIECE, disableAutoFetch: true, disableStream: !ahead }
}
