import { PdfSource } from '@/features/pdf/source'
import { Book } from '@/features/pdf/book'
import { Notebook } from '@/features/pdf/notebook'
import { prepare, take } from '@/features/pdf/prepare'
import { FRESH, readingOf } from '@/features/pdf/reading'
import { PAPER } from '@/features/pdf/read/theme'
import '@/features/pdf/pages.css'
import { prefetchPdfSource } from '@/models/workbench/files'
import { firstPixels, fling, frame, now, sleep } from './book'
import type { Job } from './job'
import { depth, type Read } from './measure'
import { call, prime, release } from './platform'

// The whole way from a press on a file to a closed reader, over the app's own `prefetchPdfSource` and a made-up engine.

const SESSION = 'bench'
/** The marks scan and the late GPU work are over by then. */
const REST_MS = 15_000
const AFTER_FLING_MS = 10_000
const AFTER_CLOSE_MS = 8_000
/** How long a pointer rests on a row before the press. */
const HOVER_MS = 300

const seen = globalThis as { pdfReads?: Read[]; pdfPaints?: number[] }

export interface Memory {
  /** Every page process together, the GPU process, and what of it is surfaces. In MB. */
  renderers: number
  gpu: number
  surfaces: number
  total: number
}
async function get<T>(path: string): Promise<T> {
  const response = await fetch(path)
  if (!response.ok) throw new Error(await response.text())
  return response.json()
}
const memory = () => get<Memory>('memory')
const work = () => get<Record<string, number>>('work')

function pane(job: Job) {
  const host = document.querySelector<HTMLDivElement>('#pane')!
  host.replaceChildren()
  const theme = job.theme ?? FRESH.theme
  host.dataset.paper = theme
  host.style.setProperty('--color-page', '#' + PAPER[theme].toString(16).padStart(6, '0'))
  return { host, theme }
}

async function readThrough(job: Job) {
  const { host, theme } = pane(job)
  const reading = { ...readingOf(await call('app.pdf.reading')), theme }
  const start = now()
  const bytes = new PdfSource(await prefetchPdfSource(SESSION, job.path))
  const bytesMs = now() - start
  const book = new Book(host, bytes, reading)
  const pixels = firstPixels(book, start)
  const notes = new Notebook(book, bytes, job.path)
  try {
    const first = await pixels
    const before = (seen.pdfReads ?? []).filter((read) => read.from < start + first.firstPixelsMs)
    const opened = {
      bytesMs, ...first, pages: book.state.pages, ratio: devicePixelRatio,
      readsBeforePixels: before.length, waitsBeforePixels: depth(before), mbBeforePixels: before.reduce((sum, read) => sum + read.bytes, 0) / 1e6,
    }
    if (job.quick) return opened
    await sleep(REST_MS)
    const atRestMB = await memory()
    const indexStart = now()
    await book.readAll()
    const findIndexMs = now() - indexStart
    seen.pdfPaints = []
    const from = await work()
    const flung = await fling(book)
    const to = await work()
    const paints: number[] = seen.pdfPaints
    const afterFlingMB = await memory()
    await sleep(AFTER_FLING_MS)
    return {
      ...opened, atRestMB, findIndexMs, ...flung, afterFlingMB, restedMB: await memory(),
      paintedPages: paints.length, paintMs: paints.reduce((sum, one) => sum + one, 0),
      flingTaskMs: (to.TaskDuration! - from.TaskDuration!) * 1000, flingScriptMs: (to.ScriptDuration! - from.ScriptDuration!) * 1000,
    }
  } finally {
    notes.close()
    book.close()
    host.replaceChildren()
  }
}

/** The pointer rests on the row, then presses: as the Files list and FirstPage do it. */
async function hoverThenPress(job: Job) {
  const { host } = pane(job)
  let readyAt = 0
  const make = OffscreenCanvas.prototype.transferToImageBitmap
  OffscreenCanvas.prototype.transferToImageBitmap = function () {
    readyAt ||= now()
    return make.call(this)
  }
  const file = SESSION + '/' + job.path
  const hovered = now()
  prepare(SESSION, job.path, host.clientWidth, file)
  await sleep(job.hoverMs ?? HOVER_MS)
  const pressed = now()
  const bytes = new PdfSource(await prefetchPdfSource(SESSION, job.path))
  const { sha256 } = bytes
  const bitmap = take(job.path, sha256, file)
  const book = new Book(host, bytes, readingOf(null))
  const pixels = firstPixels(book, pressed)
  let pressToPreparedMs: number | null = null
  if (bitmap) {
    const canvas = document.createElement('canvas')
    canvas.width = bitmap.width
    canvas.height = bitmap.height
    canvas.style.cssText = 'position:absolute;inset:0 0 auto;width:100%;z-index:1'
    canvas.getContext('bitmaprenderer')!.transferFromImageBitmap(bitmap)
    document.body.append(canvas)
    // The second frame begins after the first one was drawn.
    await frame()
    await frame()
    pressToPreparedMs = now() - pressed
  }
  const { firstPixelsMs } = await pixels
  OffscreenCanvas.prototype.transferToImageBitmap = make
  book.close()
  return { hoverToReadyMs: readyAt ? readyAt - hovered : null, pressToPreparedMs, pressToLiveMs: firstPixelsMs, pressToPixelsMs: pressToPreparedMs ?? firstPixelsMs }
}

export async function runReader(job: Job) {
  if (job.hover) return hoverThenPress(job)
  const primedEntries = job.pass === 'warm' ? await prime() : 0
  const result = await readThrough(job)
  await release(job.pass === 'cold')
  if (job.quick) return result
  const closedAt = now()
  await sleep(AFTER_CLOSE_MS)
  const closedMB = await memory()
  const later: Record<string, Memory> = {}
  // How much goes by itself, with nobody asking for it to be collected.
  if (job.settle) {
    for (const at of [20, 40, 60, 90]) {
      await sleep(closedAt + at * 1000 - now())
      later[`closed${at}sMB`] = await memory()
    }
  }
  // What is left once nothing is only waiting to be collected.
  await get('metrics?gc=1')
  await sleep(1000)
  return { ...result, primedEntries, closedMB, ...later, closedCollectedMB: await memory() }
}
