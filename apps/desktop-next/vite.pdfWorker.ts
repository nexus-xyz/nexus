import type { Plugin } from 'vite'

const STREAM = 'class ChunkedStream extends Stream'
const SUBSTREAM = /makeSubStream\((\w+),\s*(\w+),\s*(\w+)\s*=\s*null\)\s*\{/g

/**
 * pdf.js reads a file that comes in ranges through objects made for one part each, every one with a prototype of its own.
 * The JavaScript engine cannot make code fast for those, and drawing and reading text wait. For a part that is there
 * already, this gives the plain stream that pdf.js uses for a whole file.
 */
export function plainStreams(code: string): string {
  const at = code.indexOf(STREAM)
  SUBSTREAM.lastIndex = Math.max(at, 0)
  const found = at < 0 ? null : SUBSTREAM.exec(code)
  if (!found) throw new Error('pdf.js reads its ranges in another way now: see vite.pdfWorker.ts')
  const [, start, length, dict] = found
  const end = SUBSTREAM.lastIndex
  return `${code.slice(0, end)}if(this.isDataLoaded||(${length}&&${start}+${length}<=this.progressiveDataLength))return new Stream(this.bytes,${start},${length},${dict});${code.slice(end)}`
}

export const pdfWorker = (): Plugin => ({
  name: 'nexus:pdf-worker',
  transform: {
    filter: { id: /pdfjs-dist\/build\/pdf\.worker(\.min)?\.mjs/ },
    handler: (code) => (code.includes(STREAM) ? { code: plainStreams(code), map: null } : undefined),
  },
})
