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

/**
 * Its worker makes pictures on a canvas, and the browser gives that to the graphics card, which then holds hundreds of MB
 * (features/pdf/pages.css). pdf.js has no option for it that also keeps the words of comments and the pictures of notes.
 */
const CPU = 'if(typeof OffscreenCanvas!=="undefined"){const get=OffscreenCanvas.prototype.getContext;OffscreenCanvas.prototype.getContext=function(kind,options){return get.call(this,kind,kind==="2d"?{willReadFrequently:true,...options}:options)}}\n'

/** Both changes, for the app and for its bench. */
export const pdfWorkerCode = (code: string) => CPU + plainStreams(code)

export const pdfWorker = (): Plugin => ({
  name: 'nexus:pdf-worker',
  transform: {
    filter: { id: /pdfjs-dist\/build\/pdf\.worker(\.min)?\.mjs/ },
    handler: (code) => (code.includes(STREAM) ? { code: pdfWorkerCode(code), map: null } : undefined),
  },
})
