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
/** From here on the memory is that of another part of the job. */
const phase = (name: string) => get<null>('phase?name=' + name)
const explain = (name: string) => get<null>('explain?name=' + name)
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
  await phase('open')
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
    await explain('rest')
    await phase('index')
    const indexStart = now()
    await book.readAll()
    const findIndexMs = now() - indexStart
    seen.pdfPaints = []
    await phase('fling')
    const from = await work()
    const flung = await fling(book)
    const to = await work()
    const paints: number[] = seen.pdfPaints
    const afterFlingMB = await memory()
    await phase('after')
    await explain('fling')
    await sleep(AFTER_FLING_MS)
    await explain('rested')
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
  if (job.hover && !job.process) return hoverThenPress(job)
  const primedEntries = job.pass === 'warm' ? await prime() : 0
  const result = job.process ? await runProcess(job) : await readThrough(job)
  await release(job.pass === 'cold')
  if (job.quick || job.hover) return result
  await phase('closed')
  const closedAt = now()
  await sleep(AFTER_CLOSE_MS)
  const closedMB = await memory()
  await explain('closed')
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

async function runProcess(job: Job) {
  const { Pane, warmReader } = await import('@/features/pdf/process/host')
  const { setReading } = await import('./platform')
  const { host, theme } = pane(job)
  setReading({ theme })
  const style = document.createElement('style')
  style.textContent = '#pane>iframe,#pane>canvas{position:absolute;inset:0;width:100%;height:100%;border:0}'
  document.head.append(style)
  let framesToFirstPixels = 0
  let prepared = false
  if (job.hover) {
    // What the row does under a pointer (features/pdf/index.ts).
    warmReader()
    prepare(SESSION, job.path, host.clientWidth, job.path)
    await sleep(job.hoverMs ?? HOVER_MS)
  }
  await phase('open')
  const start = now()
  const source = await prefetchPdfSource(SESSION, job.path)
  const bytesMs = now() - start
  // The app shows it over the frame until the frame has drawn.
  if (job.hover) prepared = !!take(job.path, source.sha256, job.path)
  let failed = false
  let drawn = false
  const reader = new Pane(host, { source, path: job.path, file: job.path, forAgent: job.path }, {
    drawn: () => { drawn = true }, fallback: () => { failed = true }, link: () => {},
  })
  const wait = async (until: () => boolean) => {
    const since = now()
    while (!until()) {
      if (failed || now() - since > 30_000) throw new Error('Reader did not finish')
      await frame()
      if (!drawn) framesToFirstPixels++
    }
  }
  const capture = async () => {
    const image = await createImageBitmap(await (await fetch('pane.png')).blob())
    const context = new OffscreenCanvas(image.width, image.height).getContext('2d')!
    context.drawImage(image, 0, 0)
    image.close()
    return context.getImageData(0, context.canvas.height / 3, context.canvas.width, context.canvas.height / 3).data
  }
  async function respond(type: 'wheel' | 'keydown', hover: number) {
    const top = await get<number>('reader?action=scrollTopOfBook')
    await wait(() => { reader.rest(); return !host.querySelector('iframe') })
    const before = await capture()
    if (hover) {
      window.dispatchEvent(new PointerEvent('pointermove', { clientX: 10, clientY: 10 }))
      await sleep(hover)
    }
    const at = now()
    const event = type === 'wheel' ? new WheelEvent('wheel', { clientX: 220, clientY: 350, deltaY: 120, bubbles: true, cancelable: true })
      : new KeyboardEvent('keydown', { key: 'PageDown', code: 'PageDown', bubbles: true, cancelable: true })
    if (host.querySelector('canvas')) host.dispatchEvent(event)
    else await get('reader?action=' + (type === 'wheel' ? 'wheel' : 'key'))
    await wait(() => !host.querySelector('canvas'))
    for (;;) {
      const after = await capture()
      if (after.some((value, i) => value !== before[i])) {
        const elapsed = now() - at
        if (await get<number>('reader?action=scrollTopOfBook') > top) return elapsed
      }
      if (now() - at > 10_000) throw new Error('No changed pixel')
      await frame()
    }
  }
  try {
    await wait(() => drawn)
    const firstPixelsMs = now() - start
    if (job.hover) return { preparedAtPress: Number(prepared), pressToLiveMs: firstPixelsMs }
    const before = (seen.pdfReads ?? []).filter(read => read.from < start + firstPixelsMs)
    const opened = { firstPixelsMs, framesToFirstPixels, bytesMs, pages: await get<number>('reader?action=pages'), ratio: devicePixelRatio,
      readsBeforePixels: before.length, waitsBeforePixels: depth(before), mbBeforePixels: before.reduce((sum, read) => sum + read.bytes, 0) / 1e6 }
    if (job.quick) return opened
    await sleep(REST_MS)
    const atRestMB = await memory()
    await explain('rest')
    await phase('index')
    const findIndexMs = await get<number>('reader?action=index')
    await phase('fling')
    const flung = await get<object>('reader?action=fling')
    const afterFlingMB = await memory()
    await phase('after')
    await explain('fling')
    await sleep(AFTER_FLING_MS)
    const restedMB = await memory()
    await explain('rested')
    await phase('parked')
    await wait(() => { reader.rest(); return !host.querySelector('iframe') })
    await sleep(AFTER_CLOSE_MS)
    const parkedMB = await memory()
    window.dispatchEvent(new Event('focus'))
    await wait(() => !host.querySelector('canvas'))
    const wheelMs = await respond('wheel', 0)
    const keyMs = await respond('keydown', 0)
    const hoverWheelMs = await respond('wheel', HOVER_MS)
    const hoverKeyMs = await respond('keydown', HOVER_MS)
    return { ...opened, atRestMB, findIndexMs, ...flung, afterFlingMB, restedMB, parkedMB, wheelMs, keyMs, hoverWheelMs, hoverKeyMs }
  } finally { reader.close() }
}
