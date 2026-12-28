import { Book } from '@/features/pdf/book'
import { Notebook } from '@/features/pdf/notebook'
import { readingOf } from '@/features/pdf/reading'
import { PAPER } from '@/features/pdf/read/theme'
import '@/features/pdf/pages.css'
import { assemble } from '@/models/workbench/files'
import type { Job } from './job'
import { footprintMB, overlap } from './measure'
import { call, prime, release } from './platform'

const STEP_PX = 400
const FRAMES_PER_STEP = 2
const STARTUP_MS = 3000
const EARLY_SCAN_MS = 2000
const now = () => performance.now()
const frame = () => new Promise<number>((done) => requestAnimationFrame(done))

async function fileBytes(path: string) {
  const response = await fetch('frames?p=' + encodeURIComponent(path))
  if (!response.ok) throw new Error('Cannot read PDF frames')
  const { frames }: { frames: string[] } = await response.json()
  const start = now()
  const bytes = assemble(frames)
  return { bytes, bytesMs: now() - start }
}

async function footprint() {
  const raw: { renderer: string; gpu: string } = await (await fetch('footprint')).json()
  const renderer = footprintMB(raw.renderer)
  const gpu = footprintMB(raw.gpu)
  return { renderer, gpu, total: renderer === null || gpu === null ? null : renderer + gpu }
}

function firstPixels(book: Book, start: number) {
  return new Promise<{ firstPixelsMs: number; framesToFirstPixels: number }>((resolve, reject) => {
    let framesToFirstPixels = 0
    let tick = requestAnimationFrame(count)
    function count() {
      framesToFirstPixels++
      tick = requestAnimationFrame(count)
    }
    function stop() {
      cancelAnimationFrame(tick)
      observer.disconnect()
      unsubscribe()
    }
    // Book marks the canvas in pagerendered, after applying the paper colour.
    const observer = new MutationObserver(() => {
      const pane = book.host.getBoundingClientRect()
      for (const canvas of book.host.querySelectorAll('canvas[data-themed]')) {
        const box = canvas.getBoundingClientRect()
        if (box.bottom > pane.top && box.top < pane.bottom && box.right > pane.left && box.left < pane.right) {
          stop()
          resolve({ firstPixelsMs: now() - start, framesToFirstPixels })
          return
        }
      }
    })
    observer.observe(book.host, { attributes: true, attributeFilter: ['data-themed'], subtree: true, childList: true })
    const unsubscribe = book.store.subscribe(({ failed }) => {
      if (failed) {
        stop()
        reject(new Error('Book could not open the PDF'))
      }
    })
  })
}

function canvasMB(host: HTMLElement) {
  let bytes = 0
  for (const canvas of host.querySelectorAll<HTMLCanvasElement>('.page canvas')) bytes += canvas.width * canvas.height * 4
  return bytes / 1e6
}

async function fling(book: Book) {
  const { host } = book
  const atRest = canvasMB(host)
  let max = 0
  let total = 0
  let steps = 0
  let blankSteps = 0
  let longestFrameMs = 0
  let last = await frame()
  const end = host.scrollHeight - host.clientHeight
  for (let y = 0; ; y += STEP_PX) {
    host.scrollTop = Math.min(y, end)
    for (let n = 0; n < FRAMES_PER_STEP; n++) {
      const time = await frame()
      longestFrameMs = Math.max(longestFrameMs, time - last)
      last = time
    }
    steps++
    const held = canvasMB(host)
    max = Math.max(max, held)
    total += held
    if (book.state.frames.some(({ page }) => !host.querySelector(`.page[data-page-number="${page}"] canvas[data-themed]`))) blankSteps++
    if (y >= end) break
  }
  return { steps, blankSteps, longestFrameMs, canvasMB: { max, mean: total / steps, atRest } }
}

async function read(job: Job) {
  const host = document.querySelector<HTMLDivElement>('#pane')!
  host.replaceChildren()
  const reading = readingOf(await call('app.pdf.reading'))
  const theme = job.theme ?? reading.theme
  host.dataset.paper = theme
  host.style.setProperty('--color-page', '#' + PAPER[theme].toString(16).padStart(6, '0'))
  const { bytes, bytesMs } = await fileBytes(job.path)
  const tasks: PerformanceEntry[] = []
  const observer = new PerformanceObserver((list) => tasks.push(...list.getEntries()))
  observer.observe({ type: 'longtask' })
  const start = now()
  const book = new Book(host, bytes, reading)
  book.paper(theme)
  const pixels = firstPixels(book, start)
  let scanStart = 0
  let scanEnd = 0
  let scan: Promise<unknown> | undefined
  const marks = book.marks.bind(book)
  book.marks = async function* () {
    scanStart = now()
    let finish = () => {}
    scan = new Promise<void>((done) => (finish = done))
    try {
      yield* marks()
    } finally {
      scanEnd = now()
      finish()
    }
  }
  const notes = new Notebook(book, bytes, job.path)
  try {
    const opened = { bytesMs, ...await pixels, pages: book.state.pages, ratio: devicePixelRatio }
    if (job.quick) return opened
    while (now() < start + STARTUP_MS) await frame()
    const indexStart = now()
    await book.readAll()
    const findIndexMs = now() - indexStart
    const scroll = await fling(book)
    const afterFlingMB = await footprint()
    // The scan can start late if the notes worker is busy.
    if (!notes.state.ready) {
      await new Promise<void>((resolve) => {
        const stop = notes.store.subscribe(({ ready }) => {
          if (ready) {
            stop()
            resolve()
          }
        })
      })
      await frame()
    }
    await scan
    tasks.push(...observer.takeRecords())
    const spent = (from: number, to: number) => tasks.reduce((sum, task) => sum + overlap(task.startTime, task.startTime + task.duration, from, to), 0)
    const keyStart = performance.getEntriesByName('key-start')[0]?.startTime
    const keyEnd = performance.getEntriesByName('key-end')[0]?.startTime
    return {
      ...opened, ...scroll, afterFlingMB, findIndexMs,
      notesKeyMainThreadMs: keyStart === undefined || keyEnd === undefined ? null : spent(keyStart, keyEnd),
      longTasksFirst3sMs: spent(start, start + STARTUP_MS),
      marksScanMs: scanEnd - scanStart,
      marksScanFirst2sMs: overlap(scanStart, scanEnd, start, start + EARLY_SCAN_MS),
    }
  } finally {
    observer.disconnect()
    notes.close()
    book.close()
    host.replaceChildren()
  }
}

// Keep the book, notes and input bytes out of scope when collecting the closed heap.
export async function runBook(job: Job, metrics: () => Promise<{ mainHeap: number }>) {
  const beforeOpenMB = job.quick ? undefined : await footprint()
  const primedEntries = job.pass === 'warm' ? await prime() : 0
  const result = await read(job)
  await release(job.pass === 'cold')
  if (!beforeOpenMB) return result
  await frame()
  await frame()
  const { mainHeap } = await metrics()
  const closedMB = await footprint()
  const afterCloseMB = closedMB.total === null || beforeOpenMB.total === null ? null : closedMB.total - beforeOpenMB.total
  return { ...result, primedEntries, beforeOpenMB, closedMB, afterCloseMB, mainHeapAfterCloseMB: mainHeap }
}
