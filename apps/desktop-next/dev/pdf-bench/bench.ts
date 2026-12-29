import type { Job } from './job'
// Each renderer runs one job. The main process supplies the PDF and collects metrics.
import { vectorPage } from './vector'
import { CHANNEL_THRESHOLD, difference } from './vectorData'
import * as pdfjs from 'pdfjs-dist'
import type { PDFDocumentProxy, PDFPageProxy } from 'pdfjs-dist'
import { pageText, type PageText } from '../../src/renderer/src/features/pdf/read/glyphs'
import { IndexPool } from '../../src/renderer/src/features/pdf/read/indexPool'
import { indexPage, type PageIndex } from '../../src/renderer/src/features/pdf/read/pageIndex'
import { hashing, idOf, keyOf } from '../../src/renderer/src/features/pdf/read/key'
import { decode } from '../../src/renderer/src/models/workbench/bytes'
import { afterFirstPaint, marksByWindow } from '../../src/renderer/src/features/pdf/read/marks'
import { paint } from '../../src/renderer/src/features/pdf/read/themeGl'

;(globalThis as { pdfjsLib?: unknown }).pdfjsLib = pdfjs
const P = new URL('pdfjs/', location.href).href
pdfjs.GlobalWorkerOptions.workerSrc = `${P}build/pdf.worker.min.mjs`
const job = JSON.parse(new URLSearchParams(location.search).get('job')!) as Job
if (job.rw) pdfjs.GlobalWorkerOptions.rendererSrc = `${P}build/pdf.renderer.min.mjs`

const SCROLL_STEP_PX = 400
const TEXT_CACHE_PAGES = 40
const now = () => performance.now()
const r1 = (x: number) => Math.round(x * 10) / 10
function stats(xs: number[]) {
  if (!xs.length) return { n: 0 }
  const s = [...xs].sort((a, b) => a - b)
  const q = (p: number) => r1(s[Math.min(s.length - 1, Math.floor(s.length * p))]!)
  return { n: s.length, p50: q(0.5), p95: q(0.95), max: r1(s.at(-1)!), sum: Math.round(s.reduce((a, b) => a + b, 0)) }
}
const frame = () => new Promise<number>((done) => requestAnimationFrame(done))
const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms))
async function metrics(gc = true) {
  const response = await fetch(`metrics?gc=${gc ? 1 : 0}`)
  if (!response.ok) throw new Error(await response.text())
  return response.json() as Promise<{ mainHeap: number; workers: { url: string; used: number }[] }>
}
async function report(obj: object) {
  await fetch('report', { method: 'POST', body: JSON.stringify({ job, ...obj }) })
}
async function bytesOf(path: string) {
  const response = await fetch(`file?p=${encodeURIComponent(path)}`)
  if (!response.ok) throw new Error('Cannot read PDF')
  return new Uint8Array(await response.arrayBuffer())
}
let ruler: CanvasRenderingContext2D | null = null
const known = new Map<string, number>()
function measure(letter: string, family: string): number {
  const key = family + letter
  let width = known.get(key)
  if (width === undefined) {
    ruler ??= document.createElement('canvas').getContext('2d')
    if (!ruler) return 1
    ruler.font = `30px ${family}`
    known.set(key, (width = ruler.measureText(letter).width))
  }
  return width
}
// As the reader's openPdf: untrusted, nothing that runs; the assets by URL instead of its fetch factory.
const OPTS = { cMapUrl: `${P}cmaps/`, cMapPacked: true, standardFontDataUrl: `${P}standard_fonts/`, wasmUrl: `${P}wasm/`, useWorkerFetch: false, enableXfa: false, isEvalSupported: false }
function open(bytes: Uint8Array) {
  const task = pdfjs.getDocument({ data: bytes.slice(), ...OPTS, enableHWA: !!job.hwa, ...(job.disableFontFace && { disableFontFace: true }) } as Parameters<typeof pdfjs.getDocument>[0])
  return task
}
/** Device pixels a point at Fit width in a pane `job.viewW` CSS pixels wide (the GPUI bench's 728), at this screen's ratio. */
const fitScale = (page: PDFPageProxy) => ((job.viewW ?? 728) * devicePixelRatio) / page.getViewport({ scale: 1 }).width
async function draw(page: PDFPageProxy, scale: number) {
  const viewport = page.getViewport({ scale })
  const canvas = document.createElement('canvas')
  canvas.width = Math.max(1, Math.floor(viewport.width))
  canvas.height = Math.max(1, Math.floor(viewport.height))
  const t = now()
  await page.render({ canvas, viewport } as Parameters<PDFPageProxy['render']>[0]).promise
  const ms = now() - t
  const px = canvas.width * canvas.height
  canvas.width = canvas.height = 0
  return { ms, px }
}
const pick = (pages: number, count: number) => [...new Set(Array.from({ length: Math.min(count, pages) }, (_, i) => 1 + Math.floor((i * pages) / Math.min(count, pages))))]
async function readText(pdf: PDFDocumentProxy, n: number) {
  const page = await pdf.getPage(n)
  const t0 = now()
  const content = await page.getTextContent({ includeMarkedContent: true, disableNormalization: true })
  const t1 = now()
  const text = pageText(content, page.getViewport({ scale: 1 }), measure)
  const t2 = now()
  const index = indexPage(text.glyphs)
  const t3 = now()
  return { page, text, index, content: t1 - t0, glyphs: t2 - t1, index_ms: t3 - t2 }
}

const VECTOR_PAGES = 40
const SETTLE_MS = 1000

async function reference(page: PDFPageProxy, scale: number) {
  const viewport = page.getViewport({ scale: scale * devicePixelRatio })
  const canvas = document.createElement('canvas')
  canvas.width = Math.floor(viewport.width)
  canvas.height = Math.floor(viewport.height)
  canvas.style.width = canvas.width / devicePixelRatio + 'px'
  canvas.style.height = canvas.height / devicePixelRatio + 'px'
  canvas.style.display = 'block'
  await page.render({ canvas, viewport }).promise
  return canvas
}

// Readbacks allocate full-page buffers. Run them only after the final memory sample.
async function comparePage(page: PDFPageProxy, scale: number) {
  const { root, skipped, text } = await vectorPage(page, scale)
  document.body.replaceChildren(root)
  document.body.style.background = 'white'
  document.documentElement.style.overflow = 'hidden'
  await document.fonts.ready
  await frame()
  await frame()
  const height = Math.ceil(page.getViewport({ scale }).height)
  const response = await fetch('page.png?height=' + height)
  if (!response.ok) throw new Error(await response.text())
  const bitmap = await createImageBitmap(await response.blob())
  try {
    const canvas = await reference(page, scale)
    const { width, height } = canvas
    if (bitmap.width < width || bitmap.width - width > 1 || bitmap.height < height || bitmap.height - height > Math.ceil(devicePixelRatio)) {
      throw new Error('Screenshot and PDF scales differ')
    }
    const ctx = canvas.getContext('2d')!
    const expected = ctx.getImageData(0, 0, width, height)
    ctx.drawImage(bitmap, 0, 0)
    const actual = ctx.getImageData(0, 0, width, height)
    return { page: page.pageNumber, text, skipped, ...difference(expected.data, actual.data) }
  } finally {
    bitmap.close()
    root.remove()
    page.cleanup()
  }
}

async function vectorScroll(pdf: PDFDocumentProxy) {
  const host = document.getElementById('pane')!
  host.style.overflow = 'hidden'
  host.style.background = 'white'
  host.replaceChildren()
  const pages = []
  let top = 0
  for (let n = 1; n <= Math.min(VECTOR_PAGES, pdf.numPages); n++) {
    const page = await pdf.getPage(n)
    const scale = host.clientWidth / page.getViewport({ scale: 1 }).width
    const height = page.getViewport({ scale }).height
    const slot = document.createElement('div')
    slot.style.height = height + 'px'
    slot.style.overflow = 'hidden'
    host.append(slot)
    pages.push({ page, scale, slot, top, bottom: top + height })
    top += height
  }
  async function sample() {
    await sleep(SETTLE_MS)
    const memory = await metrics()
    const footprint = job.footprint ? await (await fetch('footprint')).json() : undefined
    return { memory, footprint }
  }
  const empty = await sample()
  let atRest
  const timings: { page: number; build_ms: number; throughNextPaint_ms: number }[] = []
  const gaps: number[] = []
  const end = Math.max(0, host.scrollHeight - host.clientHeight)
  let last = await frame()
  for (let y = 0; ; y = Math.min(y + SCROLL_STEP_PX, end)) {
    host.scrollTop = y
    const pending = []
    for (const item of pages) {
      const { page, scale, slot, top, bottom } = item
      if (bottom <= y || top >= y + host.clientHeight) {
        if (slot.firstChild) {
          slot.replaceChildren()
          page.cleanup()
        }
      } else if (!slot.firstChild) {
        const start = now()
        slot.append(job.canvasControl ? await reference(page, scale) : (await vectorPage(page, scale)).root)
        pending.push({ page: page.pageNumber, start, build_ms: now() - start })
      }
    }
    // Two frame callbacks bracket a paint opportunity, not a GPU completion fence.
    for (let i = 0; i < 2; i++) {
      const stamp = await frame()
      if (y) gaps.push(stamp - last)
      last = stamp
    }
    for (const { page, start, build_ms } of pending) timings.push({ page, build_ms, throughNextPaint_ms: now() - start })
    if (!y) {
      atRest = await sample()
      last = await frame()
    }
    if (y === end) break
  }
  const afterScroll = await sample()
  host.replaceChildren()
  const comparisons = []
  if (!job.canvasControl) {
    for (const { page, scale } of pages) comparisons.push(await comparePage(page, scale))
  }
  return {
    mode: job.canvasControl ? 'canvas' : 'vector', dpr: devicePixelRatio, pages: pages.length,
    empty, atRest, afterScroll, timings, frameGaps: stats(gaps),
    build_ms: stats(timings.map(t => t.build_ms)),
    throughNextPaint_ms: stats(timings.map(t => t.throughNextPaint_ms)),
    channelThreshold: CHANNEL_THRESHOLD, comparisons,
  }
}

const jobs: Record<Job['kind'], () => Promise<object>> = {
  async park() {
    const ready = import('./book').then(async ({ openHost }) => {
      performance.mark('host-script')
      const bytes = await bytesOf(job.path)
      performance.mark('host-bytes')
      return openHost(bytes, job.resume)
    })
    Object.assign(window, { ready })
    // The shell owns reporting and ends this host by destroying its renderer.
    return new Promise<never>(() => {})
  },

  async book() {
    return (await import('./book')).runBook(job, metrics)
  },

  async reader() {
    return (await import('./reader')).runReader(job)
  },

  /** Main measures it: its page only draws a ground. */
  async blank() {
    return {}
  },

  async vector() {
    const task = open(await bytesOf(job.path))
    try {
      return await vectorScroll(await task.promise)
    } finally {
      await task.destroy()
    }
  },

  async baseline() {
    await sleep(1500)
    return { metrics: await metrics(), footprint: job.footprint ? await (await fetch('footprint')).json() : undefined }
  },

  async transport() {
    const m0 = await metrics()
    const got = (await (await fetch(`frames?p=${encodeURIComponent(job.path)}`)).json()) as { shaMs: number; buildMs: number; frames: string[] }
    const t0 = now()
    let clone = 0
    for (const f of got.frames) clone += structuredClone(f).length
    const t1 = now()
    const parts: Uint8Array[] = []
    let parseMs = 0
    for (const f of got.frames) {
      const s = now()
      const content = (JSON.parse(f) as { result: { content: string } }).result.content
      parseMs += now() - s
      parts.push(decode(content))
    }
    const t2 = now()
    const bytes = new Uint8Array(parts.reduce((sum, one) => sum + one.length, 0))
    let at = 0
    for (const one of parts) {
      bytes.set(one, at)
      at += one.length
    }
    const t3 = now()
    const copy = bytes.slice()
    const t4 = now()
    const m1 = await metrics(false)
    const t5 = now()
    const raw = await bytesOf(job.path)
    const t6 = now()
    const key = await keyOf(bytes)
    const t7 = now()
    const id = idOf(bytes)
    const t8 = now()
    const one = hashing(bytes, 0)
    while (!one.next().done);
    const syncPass = now() - t8
    const frameChars = got.frames.reduce((sum, f) => sum + f.length, 0)
    return {
      size: bytes.length,
      frames: got.frames.length,
      frameMB: r1(frameChars / 1e6),
      engineSide_sha256_ms: r1(got.shaMs),
      engineSide_base64_json_ms_node: r1(got.buildMs),
      postMessageCopy_ms_structuredClone: r1(t1 - t0),
      parse_and_decode_ms: r1(t2 - t1),
      concat_ms: r1(t3 - t2),
      slice_for_worker_ms: r1(t4 - t3),
      renderer_side_total_ms: r1(t4 - t1),
      raw_fetch_arraybuffer_ms: r1(t6 - t5),
      keyOf_two_xxh64_ms: r1(t7 - t6),
      idOf_ms: r1(t8 - t7),
      xxh64_one_pass_sync_ms: r1(syncPass),
      json_parse_ms: r1(parseMs),
      key,
      id: !!id,
      heldDuringRead: { before: m0, after: m1 },
      sameBytes: raw.length === copy.length && raw.every((byte, i) => byte === copy[i]) && clone > 0,
    }
  },

  async micro() {
    const got = (await (await fetch(`frames?p=${encodeURIComponent(job.path)}`)).json()) as { frames: string[] }
    const contents = got.frames.map((f) => (JSON.parse(f) as { result: { content: string } }).result.content)
    const out: Record<string, number> = {}
    const time = (name: string, work: () => unknown) => {
      const t = now()
      work()
      out[name] = r1(now() - t)
    }
    time('decode_app', () => contents.map(decode))
    time('decode_app_warm', () => contents.map(decode))
    const from = (Uint8Array as unknown as { fromBase64?: (s: string) => Uint8Array }).fromBase64
    if (from) time('Uint8Array_fromBase64', () => contents.map((c) => from(c)))
    const bytes = await bytesOf(job.path)
    time('xxh64_one_pass_sync', () => {
      const work = hashing(bytes, 0)
      while (!work.next().done);
    })
    time('plain_loop_100M', () => {
      let s = 0
      for (let i = 0; i < 1e8; i++) s = (s + i * 7) | 0
      return s
    })
    return out
  },

  /** Draw cost without pdf.js's wait for a frame between steps (intent print draws in one go). */
  async compute() {
    const bytes = await bytesOf(job.path)
    const task = open(bytes)
    const pdf = await task.promise
    const display: number[] = []
    const print: number[] = []
    const printWarm: number[] = []
    for (let n = 1; n <= pdf.numPages; n += job.step ?? 5) {
      const page = await pdf.getPage(n)
      const viewport = page.getViewport({ scale: fitScale(page) })
      const canvas = document.createElement('canvas')
      canvas.width = Math.floor(viewport.width)
      canvas.height = Math.floor(viewport.height)
      let t = now()
      await page.render({ canvas, viewport, intent: 'print' } as Parameters<PDFPageProxy['render']>[0]).promise
      print.push(now() - t)
      t = now()
      await page.render({ canvas, viewport, intent: 'print' } as Parameters<PDFPageProxy['render']>[0]).promise
      printWarm.push(now() - t)
      t = now()
      await page.render({ canvas, viewport } as Parameters<PDFPageProxy['render']>[0]).promise
      display.push(now() - t)
      canvas.width = canvas.height = 0
      page.cleanup()
    }
    await task.destroy()
    return { pages: pdf.numPages, printIntent_noFrameWait: stats(print), printIntent_warmOpList: stats(printWarm), displayIntent: stats(display) }
  },

  async indexEqual() {
    const bytes = await bytesOf(job.path)
    const task = open(bytes)
    const pdf = await task.promise
    const pool = new IndexPool(bytes, pdf.numPages, 6)
    const folded: string[] = []
    const differences: number[] = []
    try {
      await pool.all(1, (n, index) => { folded[n - 1] = index.folded })
      for (let n = 1; n <= pdf.numPages; n++) {
        const { page, index } = await readText(pdf, n)
        if (index.folded !== folded[n - 1]) differences.push(n)
        page.cleanup()
      }
      return { pages: pdf.numPages, differences: differences.length, differingPages: differences }
    } finally {
      pool.close()
      await task.destroy()
    }
  },

  /** The whole book's text over k pdf.js workers at once, each its own document over the same bytes. */
  async parallel() {
    const bytes = await bytesOf(job.path)
    const out: Record<string, number> = {}
    if (job.pool) {
      const task = open(bytes)
      const { numPages } = await task.promise
      await task.destroy()
      const start = now()
      const pool = new IndexPool(bytes, numPages, 6, job.pool === 'content' ? measure : undefined)
      try {
        let pages = 0
        await pool.all(1, () => pages++)
        return { pages, pool_ms: Math.round(now() - start) }
      } finally {
        pool.close()
      }
    }
    for (const k of [1, 2, 4, 8]) {
      const t0 = now()
      const tasks = Array.from({ length: k }, () => open(bytes))
      const pdfs = await Promise.all(tasks.map((task) => task.promise))
      const pages = pdfs[0]!.numPages
      await Promise.all(
        pdfs.map(async (pdf, w) => {
          for (let n = 1 + w; n <= pages; n += k) {
            const one = await readText(pdf, n)
            one.page.cleanup()
          }
        }),
      )
      out[`workers_${k}_ms`] = Math.round(now() - t0)
      await Promise.all(tasks.map((task) => task.destroy()))
    }
    return out
  },

  async open() {
    const bytes = await bytesOf(job.path)
    const runs: { open: number; firstPixels: number; page1: number; labels: number; outline: number }[] = []
    let pages = 0
    let failed: string | undefined
    for (let n = 0; n < (job.runs ?? 5); n++) {
      const t0 = now()
      const task = open(bytes)
      try {
        const pdf = await task.promise
        const t1 = now()
        pages = pdf.numPages
        const page = await pdf.getPage(1)
        const t2 = now()
        await draw(page, fitScale(page))
        const t3 = now()
        await pdf.getPageLabels().catch(() => null)
        const t4 = now()
        await pdf.getOutline().catch(() => null)
        const t5 = now()
        runs.push({ open: t1 - t0, page1: t2 - t1, firstPixels: t3 - t0, labels: t4 - t3, outline: t5 - t4 })
      } catch (error) {
        failed = String(error)
      }
      await task.destroy()
    }
    const med = (key: keyof (typeof runs)[number]) => stats(runs.map((run) => run[key])).p50
    return { pages, size: bytes.length, failed, open_ms: med('open'), getPage1_ms: med('page1'), firstPixels_ms: med('firstPixels'), labels_ms: med('labels'), outline_ms: med('outline'), runs: runs.length, all: runs.map((r) => r1(r.firstPixels)) }
  },

  async render() {
    const bytes = await bytesOf(job.path)
    const task = open(bytes)
    const pdf = await task.promise
    const m0 = await metrics()
    const fit: number[] = []
    const fitWarm: number[] = []
    const zoom: number[] = []
    const zoomWarm: number[] = []
    const failed: number[] = []
    const slow: [number, number][] = []
    let px = 0
    const t0 = now()
    for (let n = 1; n <= pdf.numPages; n += job.step ?? 1) {
      try {
        const page = await pdf.getPage(n)
        const one = await draw(page, fitScale(page))
        fit.push(one.ms)
        px = Math.max(px, one.px)
        slow.push([n, r1(one.ms)])
        if ((n - 1) % 10 === 0) fitWarm.push((await draw(page, fitScale(page) * 1.01)).ms)
        page.cleanup()
      } catch {
        failed.push(n)
      }
    }
    const wall = now() - t0
    const m1 = await metrics()
    for (let n = 1; n <= pdf.numPages; n += job.zoomStep ?? 5) {
      try {
        const page = await pdf.getPage(n)
        zoom.push((await draw(page, 2 * devicePixelRatio)).ms)
        zoomWarm.push((await draw(page, 2 * devicePixelRatio * 1.01)).ms)
        page.cleanup()
      } catch {
        failed.push(n)
      }
    }
    slow.sort((a, b) => b[1] - a[1])
    const foot = job.footprint ? await (await fetch('footprint')).json() : undefined
    await task.destroy()
    await sleep(1000)
    const footClosed = job.footprint ? await (await fetch('footprint')).json() : undefined
    if (job.footprint) return { pages: pdf.numPages, fit: stats(fit), footprint: foot, footprintClosed: footClosed, metricsAfterAllPages: m1 }
    return { pages: pdf.numPages, dpr: devicePixelRatio, fitMP: r1(px / 1e6), fit: stats(fit), fitWarm_sameOpList: stats(fitWarm), zoom200: stats(zoom), zoom200Warm_sameOpList: stats(zoomWarm), wholeBookFit_ms: Math.round(wall), slowest: slow.slice(0, 6), failed, metricsBefore: m0, metricsAfterAllPages: m1 }
  },

  async text() {
    const bytes = await bytesOf(job.path)
    const task = open(bytes)
    const pdf = await task.promise
    const m0 = await metrics()
    const content: number[] = []
    const glyphs: number[] = []
    const index: number[] = []
    const texts: PageText[] = []
    const indexes: PageIndex[] = []
    let glyphCount = 0
    let folded = 0
    const t0 = now()
    for (let n = 1; n <= pdf.numPages; n++) {
      const one = await readText(pdf, n)
      content.push(one.content)
      glyphs.push(one.glyphs)
      index.push(one.index_ms)
      texts.push(one.text)
      indexes.push(one.index)
      glyphCount += one.text.glyphs.length
      folded += one.index.folded.length
      one.page.cleanup()
    }
    const wall = now() - t0
    const m1 = await metrics()
    texts.length = 0
    const m2 = await metrics()
    indexes.length = 0
    const m3 = await metrics()
    const t1 = now()
    let annots = 0
    for (let n = 1; n <= pdf.numPages; n++) annots += (await (await pdf.getPage(n)).getAnnotations()).length
    const annotMs = now() - t1
    await task.destroy()
    return {
      pages: pdf.numPages,
      glyphs: glyphCount,
      foldedChars: folded,
      getTextContent: stats(content),
      pageText: stats(glyphs),
      indexPage: stats(index),
      wholeBook_ms: Math.round(wall),
      heldAllPageText_MB: r1(m1.mainHeap - m2.mainHeap),
      heldAllIndexes_MB: r1(m2.mainHeap - m3.mainHeap),
      mainHeap: { open: m0.mainHeap, withAll: m1.mainHeap },
      workerHeapAfter: m1.workers,
      annotations: annots,
      getAnnotationsAllPages_ms: Math.round(annotMs),
    }
  },

  async quick() {
    const bytes = await bytesOf(job.path)
    const t0 = now()
    const task = open(bytes)
    let pdf: PDFDocumentProxy
    try {
      pdf = await task.promise
    } catch (error) {
      return { failed: String(error) }
    }
    const t1 = now()
    const p1 = await pdf.getPage(1)
    await draw(p1, fitScale(p1))
    const t2 = now()
    const fit: number[] = []
    const failed: number[] = []
    for (const n of pick(pdf.numPages, 12)) {
      try {
        const page = await pdf.getPage(n)
        fit.push((await draw(page, fitScale(page))).ms)
        page.cleanup()
      } catch {
        failed.push(n)
      }
    }
    const t3 = now()
    let glyphCount = 0
    const perPage: number[] = []
    for (let n = 1; n <= pdf.numPages; n++) {
      const s = now()
      try {
        const one = await readText(pdf, n)
        glyphCount += one.text.glyphs.length
        one.page.cleanup()
      } catch {
        failed.push(-n)
      }
      perPage.push(now() - s)
    }
    const t4 = now()
    const m = await metrics()
    await task.destroy()
    return { pages: pdf.numPages, size: bytes.length, open_ms: r1(t1 - t0), firstPixels_ms: r1(t2 - t0), fitSample: stats(fit), textAllPages_ms: Math.round(t4 - t3), textPerPage: stats(perPage), glyphs: glyphCount, failed, metrics: m }
  },

  async viewer() {
    const m0 = await metrics()
    const { EventBus, PDFLinkService, PDFViewer } = await import('pdfjs-dist/web/pdf_viewer.mjs')
    const bytes = await bytesOf(job.path)
    const m1 = await metrics()
    const host = document.getElementById('pane') as HTMLDivElement
    const pages = host.querySelector('.pdfViewer') as HTMLDivElement
    const bus = new EventBus()
    const links = new PDFLinkService({ eventBus: bus })
    const viewer = new PDFViewer({ container: host, viewer: pages, eventBus: bus, linkService: links, removePageBorders: true, annotationMode: job.disableLayers ? pdfjs.AnnotationMode.DISABLE : pdfjs.AnnotationMode.ENABLE_STORAGE, ...(job.disableLayers && { textLayerMode: 0 }), enableHWA: !!job.hwa } as ConstructorParameters<typeof PDFViewer>[0])
    links.setViewer(viewer)
    const marks: Record<string, number> = {}
    const t0 = now()
    let scanning: Promise<void> | undefined
    let closed = false
    async function scanMarks() {
      await afterFirstPaint(t0)
      if (closed) return
      const visible = (viewer as unknown as { _getVisiblePages(): { views: { id: number }[] } })._getVisiblePages().views
      const windowPages = visible.length ? visible.map(({ id }) => id) : [viewer.currentPageNumber]
      marks.scanStart = now() - t0
      for await (const batch of marksByWindow(pdf, () => closed, windowPages)) {
        marks.found = (marks.found ?? 0) + batch.length
      }
      if (!closed) marks.scanEnd = now() - t0
    }
    let rendered = 0
    let paintMs = 0
    bus.on('pagesinit', () => {
      marks.pagesinit = now() - t0
      viewer.currentScaleValue = 'page-width'
    })
    bus.on('pagesloaded', () => (marks.pagesloaded = now() - t0))
    bus.on('pagerendered', ({ source, cssTransform }: { source: { id: number; canvas?: HTMLCanvasElement }; cssTransform?: boolean }) => {
      rendered++
      marks.firstPixels ??= now() - t0
      if (job.marks && !cssTransform && source.canvas) scanning ??= scanMarks()
      if (job.theme === 'dark' && !cssTransform && source.canvas) {
        const s = now()
        paint(source.canvas, 'dark')
        paintMs += now() - s
      }
    })
    bus.on('textlayerrendered', () => (marks.firstText ??= now() - t0))
    // As Book.look: the letters of the pages in view, 40 held.
    const texts = new Map<number, PageText>()
    const task = open(bytes)
    const pdf = await task.promise
    const pool = job.pool && new IndexPool(bytes, pdf.numPages, 6, job.pool === 'content' ? measure : undefined)
    const pending = new Set<number>()
    let textError: unknown
    marks.open = now() - t0
    viewer.setDocument(pdf)
    links.setDocument(pdf)
    while (marks.firstPixels === undefined || (!job.disableLayers && marks.firstText === undefined) || marks.pagesloaded === undefined) await sleep(5)
    await sleep(1000)
    const m2 = await metrics()
    const held = () => {
      const all = Array.from(pages.querySelectorAll('canvas'))
      return { canvases: all.length, MB: r1(all.reduce((sum, c) => sum + c.width * c.height * 4, 0) / 1e6), spans: pages.querySelectorAll('.textLayer span').length, nodes: pages.querySelectorAll('*').length }
    }
    const atRest = held()
    // Scroll the whole book 400 CSS px each two frames: a fast fling (~10 pages a second).
    const canvasMB: number[] = []
    const gaps: number[] = []
    let blank = 0
    let steps = 0
    const mids: object[] = []
    let last = now()
    const endY = host.scrollHeight - host.clientHeight
    for (let y = 0; y <= endY; y += SCROLL_STEP_PX) {
      host.scrollTop = y
      gaps.push((await frame()) - last)
      last = now()
      gaps.push((await frame()) - last)
      last = now()
      steps++
      const h = held()
      canvasMB.push(h.MB)
      const visible = (viewer as unknown as { _getVisiblePages(): { views: { id: number; view: { renderingState: number } }[] } })._getVisiblePages().views
      if (visible.some((one) => one.view.renderingState !== 3)) blank++
      if (job.text !== false)
        for (const one of visible)
          if (!texts.has(one.id) && !pending.has(one.id)) {
            pending.add(one.id)
            const read = pool ? pool.page(one.id).then(({ text }) => text) : pdf.getPage(one.id).then(async (page) =>
              pageText(await page.getTextContent({ includeMarkedContent: true, disableNormalization: true }), page.getViewport({ scale: 1 }), measure))
            void read.then((text) => {
              texts.set(one.id, text)
              for (const old of texts.keys()) if (texts.size > TEXT_CACHE_PAGES && old !== one.id) texts.delete(old)
            }, (error) => {
              if (!closed) textError ??= error
            }).finally(() => pending.delete(one.id))
          }
      // Release canvases outside the requested page buffer.
      if (job.buffer !== undefined) {
        const near = new Set(visible.flatMap(({ id }) => Array.from({ length: 2 * job.buffer! + 1 }, (_, k) => id - job.buffer! + k)))
        for (const view of viewer.getCachedPageViews() as Set<{ id: number; renderingState: number; destroy(): void }>) if (!near.has(view.id) && view.renderingState === 3) view.destroy()
      }
      if (steps % 300 === 0) mids.push({ step: steps, ...(await metrics(false)), canvasMB: h.MB })
    }
    await sleep(2000)
    const m3 = await metrics()
    const foot = job.footprint ? await (await fetch('footprint')).json() : undefined
    const pressed = job.footprint ? (await fetch('pressure'), await (await fetch('footprint')).json()) : undefined
    let fontFaces = 0
    document.fonts.forEach(() => fontFaces++)
    const end = { ...held(), fontFaces }
    let snapshot
    if (job.snapshot) {
      const response = await fetch('snapshot')
      if (!response.ok) throw new Error(await response.text())
      snapshot = await response.text()
    }
    closed = true
    await scanning
    pool?.close()
    if (textError) throw textError
    viewer.setDocument(null as unknown as PDFDocumentProxy)
    links.setDocument(null)
    await task.destroy()
    host.innerHTML = ''
    await sleep(1500)
    const m4 = await metrics()
    return {
      pages: pdf.numPages,
      scrollSteps: steps,
      snapshot,
      dpr: devicePixelRatio,
      marks: Object.fromEntries(Object.entries(marks).map(([k, v]) => [k, r1(v)])),
      rendered,
      darkPaint_ms: r1(paintMs),
      atRest,
      canvasHeldWhileScrolling_MB: { max: Math.max(...canvasMB), mean: r1(canvasMB.reduce((a, b) => a + b, 0) / canvasMB.length) },
      blankSteps: blank,
      frameGaps: stats(gaps),
      longFrames_over50ms: gaps.filter((g) => g > 50).length,
      end,
      metrics: { empty: m0, viewerLoaded: m1, openAtRest: m2, afterScroll: m3, closed: m4, mids },
      footprint: foot,
      footprintAfterPressure: pressed,
    }
  },
}

void (async () => {
  try {
    await report({ result: await jobs[job.kind]() })
  } catch (error) {
    await report({ error: String(error), stack: (error as Error).stack?.slice(0, 600) })
  }
  await fetch('next')
})()
