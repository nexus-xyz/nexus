import { getDocument } from 'pdfjs-dist'
// Register WorkerMessageHandler locally so pdf.js uses its loopback port inside this worker.
import 'pdfjs-dist/build/pdf.worker.mjs'
import { Assets } from '@/services/pdfAssets'
import { ranges } from '../range'
import { indexReader, type Request, type RangeRequest, type RangeAnswer } from './indexReader'

const widths = new Map<string, number>()
let ruler: OffscreenCanvasRenderingContext2D | null | undefined
let next = 0
const pending = new Map<number, (bytes: Uint8Array) => void>()
function request(begin: number, end: number) {
  return new Promise<Uint8Array>((resolve) => {
    const id = ++next
    pending.set(id, resolve)
    self.postMessage({ type: 'range', id, begin, end } satisfies RangeRequest)
  })
}
const read = indexReader((data, password, size) => {
  const options = {
    ...(size === undefined ? { data } : ranges({ size, head: data, read: request }, () => self.postMessage({ type: 'failed' }))),
    password, BinaryDataFactory: Assets, useWorkerFetch: false, isOffscreenCanvasSupported: false,
    enableXfa: false, isEvalSupported: false,
  }
  return getDocument(options).promise
}, (letter, family) => {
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

self.onmessage = async ({ data }: MessageEvent<Request | RangeAnswer>) => {
  if (data.type === 'range') {
    const arrived = pending.get(data.id)
    pending.delete(data.id)
    if (typeof arrived === 'function') arrived(data.bytes)
    return
  }
  const reply = await read(data)
  if (!reply) return
  const transfer = 'index' in reply ? [reply.index.starts.buffer, reply.index.textStarts.buffer] : []
  self.postMessage(reply, { transfer })
}
