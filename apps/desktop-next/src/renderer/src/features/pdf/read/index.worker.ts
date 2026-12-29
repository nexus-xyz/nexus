import { getDocument } from 'pdfjs-dist'
// Register WorkerMessageHandler locally so pdf.js uses its loopback port inside this worker.
import 'pdfjs-dist/build/pdf.worker.mjs'
import { Assets } from '@/services/pdfAssets'
import { indexReader, type Request } from './indexReader'

const widths = new Map<string, number>()
let ruler: OffscreenCanvasRenderingContext2D | null | undefined
const read = indexReader((data, password) => getDocument({
  data, password, BinaryDataFactory: Assets, useWorkerFetch: false, isOffscreenCanvasSupported: false,
  enableXfa: false, isEvalSupported: false,
} as Parameters<typeof getDocument>[0]).promise, (letter, family) => {
  const key = family + letter
  let width = widths.get(key)
  if (width === undefined) {
    ruler ??= new OffscreenCanvas(1, 1).getContext('2d')
    if (!ruler) return 1
    ruler.font = `30px ${family}`
    widths.set(key, (width = ruler.measureText(letter).width))
  }
  return width
})

self.onmessage = async ({ data }: MessageEvent<Request>) => {
  const reply = await read(data)
  if (!reply) return
  const transfer = 'index' in reply ? [reply.index.starts.buffer, reply.index.textStarts.buffer] : []
  self.postMessage(reply, { transfer })
}
