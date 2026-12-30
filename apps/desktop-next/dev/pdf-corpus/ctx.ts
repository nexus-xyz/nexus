import { ocrText } from '../../src/renderer/src/features/pdf/read/ocrText'
import { scanPage } from './ocr'
import { readFileSync } from 'node:fs'
import { basename, dirname, isAbsolute, join, resolve } from 'node:path'
import { createCanvas } from '@napi-rs/canvas'
// pdf.js asks Node for its legacy build, which brings the canvas classes of @napi-rs/canvas that its drawing needs.
import * as pdfjs from 'pdfjs-dist/legacy/build/pdf.mjs'
import type { PDFDocumentProxy } from 'pdfjs-dist'
import { Blocks } from '../../src/renderer/src/features/pdf/read/blocks'
import { type Info, oneLine } from '../../src/renderer/src/features/pdf/read/citation'
import { type Glyph, type PageText, pageText } from '../../src/renderer/src/features/pdf/read/glyphs'
import { type Labels, printedLabels } from '../../src/renderer/src/features/pdf/read/labels'
import { inferLabels } from '../../src/renderer/src/features/pdf/read/labelsInfer'
import { type Entry, type Item, readOutline, type Spot } from '../../src/renderer/src/features/pdf/read/outline'
import { fold, indexPage, type PageIndex } from '../../src/renderer/src/features/pdf/read/pageIndex'
import { type Page } from '../../src/renderer/src/features/pdf/read/text'
import { installed, type PageTruth, readPage, type Rect, wordCount } from './truth'

// The PDF open for the checks: its bytes, what the reader reads when it opens it (pages, labels, outline, info), and
// caches of each page's letters, find index and poppler's reading. Pdf.js runs in Node the way the reader runs it in the
// window; the one thing that differs is where its canvas comes from (@napi-rs/canvas, which pdf.js itself uses in Node).

export type Verdict = 'pass' | 'fail' | 'skip'
export interface Outcome {
  verdict: Verdict
  detail: string
}
export const pass = (detail: string): Outcome => ({ verdict: 'pass', detail })
export const fail = (detail: string): Outcome => ({ verdict: 'fail', detail })
export const skip = (detail: string): Outcome => ({ verdict: 'skip', detail })

/** How many pages the sampled checks look at. */
export const SAMPLE = 12

const FONTS = `${resolve(import.meta.dirname, '../../node_modules/pdfjs-dist/standard_fonts')}/`
const CMAPS = `${resolve(import.meta.dirname, '../../node_modules/pdfjs-dist/cmaps')}/`
/** The decoders of scanned pages (JBIG2, JPEG 2000) and the colour profiles: without them a scan draws blank. */
const WASM = `${resolve(import.meta.dirname, '../../node_modules/pdfjs-dist/wasm')}/`
const ICCS = `${resolve(import.meta.dirname, '../../node_modules/pdfjs-dist/iccs')}/`

/** The file open in pdf.js, as `openPdf` of the reader opens it: untrusted, no scripts, nothing from the network. */
export function openNode(bytes: Uint8Array) {
  const task = pdfjs.getDocument({ data: new Uint8Array(bytes), standardFontDataUrl: FONTS, cMapUrl: CMAPS, cMapPacked: true, wasmUrl: WASM, iccUrl: ICCS, useWorkerFetch: false, enableXfa: false, isEvalSupported: false, verbosity: Number(process.env.PDF_VERBOSITY ?? 0) } as Parameters<typeof pdfjs.getDocument>[0])
  return { pdf: task.promise, close: () => void task.destroy().catch(() => {}) }
}

let ruler: ReturnType<ReturnType<typeof createCanvas>['getContext']> | undefined
const known = new Map<string, number>()
/** As `measure` of the reader: how wide a letter is in a family, in one unit. Only shares of it count. */
export function measure(letter: string, family: string): number {
  const key = family + letter
  let width = known.get(key)
  if (width === undefined) {
    try {
      ruler ??= createCanvas(1, 1).getContext('2d')
      ruler.font = `30px ${family}`
      width = ruler.measureText(letter).width
    } catch {
      width = 1
    }
    known.set(key, width)
  }
  return width
}

/** The text as the reader reads a page of it. */
export async function readText(pdf: PDFDocumentProxy, number: number): Promise<PageText> {
  const page = await pdf.getPage(number)
  try {
    return pageText(await page.getTextContent({ includeMarkedContent: true, disableNormalization: true }), page.getViewport({ scale: 1 }), measure)
  } finally {
    page.cleanup()
  }
}

/** Where a destination goes, as `Book.goesTo` of the reader works it out (a copy: the original needs the window). */
export async function goesTo(pdf: PDFDocumentProxy, dest: unknown): Promise<Spot | undefined> {
  const explicit = typeof dest === 'string' ? await pdf.getDestination(dest) : dest
  if (!Array.isArray(explicit)) return
  const [ref, kind, ...rest] = explicit as [unknown, { name?: string } | undefined, ...(number | null)[]]
  const page = typeof ref === 'number' ? ref + 1 : ref && typeof ref === 'object' ? (await pdf.getPageIndex(ref as Parameters<typeof pdf.getPageIndex>[0])) + 1 : 0
  if (!(page >= 1 && page <= pdf.numPages)) return
  const name = kind?.name
  const top = name === 'XYZ' ? rest[1] : name === 'FitH' || name === 'FitBH' ? rest[0] : name === 'FitR' ? rest[3] : undefined
  if (typeof top !== 'number') return { page, down: 0 }
  const viewport = (await pdf.getPage(page)).getViewport({ scale: 1 })
  const [, y] = viewport.convertToViewportPoint(0, top) as [number, number]
  return { page, down: Math.min(Math.max(y / viewport.height, 0), 1) }
}

export interface Drawn {
  width: number
  height: number
  /** RGBA, eight bits a channel. */
  data: Uint8ClampedArray
}
/** Draws a page at `scale` pixels a point (smaller when that would pass 4096 pixels a side). */
export async function drawPage(pdf: PDFDocumentProxy, number: number, scale: number): Promise<Drawn> {
  const page = await pdf.getPage(number)
  try {
    const [width, height] = [page.getViewport({ scale: 1 }).width, page.getViewport({ scale: 1 }).height]
    const fitted = Math.min(scale, 4096 / Math.max(width, height, 1))
    const viewport = page.getViewport({ scale: fitted })
    const canvas = createCanvas(Math.max(Math.ceil(viewport.width), 1), Math.max(Math.ceil(viewport.height), 1))
    const context = canvas.getContext('2d')
    context.fillStyle = '#fff'
    context.fillRect(0, 0, canvas.width, canvas.height)
    await page.render({ canvas: canvas as unknown as HTMLCanvasElement, canvasContext: context as unknown as CanvasRenderingContext2D, viewport }).promise
    const image = context.getImageData(0, 0, canvas.width, canvas.height)
    return { width: canvas.width, height: canvas.height, data: new Uint8ClampedArray(image.data.buffer, image.data.byteOffset, image.data.byteLength) }
  } finally {
    page.cleanup()
  }
}

/** One PDF of the corpus, as its manifest lists it. */
export interface Entry_ {
  id: string
  path: string
  kind: string
  layout: string
}

const kindOf = (word: string | undefined) => ['book', 'article', 'paper'].find((kind) => word?.toLowerCase().startsWith(kind))

/** The PDFs of `folder`/manifest.json: a list (or an object holding one under `pdfs`, `files`, `items`, `entries` or `documents`, or an object of entries by id) of entries with a `path` (relative to the folder), and optionally `id`, `kind` and `layout`. */
export function readManifest(folder: string): Entry_[] {
  const json = JSON.parse(readFileSync(join(folder, 'manifest.json'), 'utf8')) as unknown
  let items: [string | undefined, Record<string, unknown>][]
  if (Array.isArray(json)) items = json.map((item) => [undefined, item as Record<string, unknown>])
  else if (json && typeof json === 'object') {
    const map = json as Record<string, unknown>
    const list = ['pdfs', 'files', 'items', 'entries', 'documents'].map((key) => map[key]).find(Array.isArray) as Record<string, unknown>[] | undefined
    items = list ? list.map((item) => [undefined, item]) : Object.entries(map).map(([id, item]) => [id, item as Record<string, unknown>])
  } else throw new Error('manifest.json is neither a list nor an object')
  const text = (item: Record<string, unknown>, keys: string[]) => keys.map((key) => item[key]).find((value): value is string => typeof value === 'string')
  const entries: Entry_[] = []
  for (const [key, item] of items) {
    const relative = text(item, ['path', 'file', 'pdf'])
    if (!relative) continue
    const path = isAbsolute(relative) ? relative : join(folder, relative)
    const id = text(item, ['id', 'name', 'slug']) ?? key ?? basename(path).replace(/\.[^.]*$/, '')
    const kind = kindOf(text(item, ['kind', 'category', 'type'])) ?? kindOf(id) ?? kindOf(basename(dirname(path))) ?? 'other'
    entries.push({ id, path, kind, layout: text(item, ['layout']) ?? '' })
  }
  return entries
}

export class Ctx {
  readonly poppler = installed('pdftotext')
  readonly qpdf = installed('qpdf')
  private readonly texts = new Map<number, PageText>()
  private readonly blocked = new Map<number, Blocks>()
  private readonly indexes = new Map<number, PageIndex>()
  private readonly scans = new Map<number, NonNullable<Awaited<ReturnType<typeof scanPage>>>>()
  private readonly truths = new Map<number, PageTruth | undefined>()
  private sampled?: number[]
  private readonly sizes = new Map<number, [number, number]>()

  private constructor(
    readonly path: string,
    readonly bytes: Uint8Array,
    readonly pdf: PDFDocumentProxy,
    readonly pages: number,
    readonly labels: Labels,
    readonly info: Info,
    readonly outline: readonly Entry[],
    private readonly file: ReturnType<typeof openNode>,
  ) {}

  /** Opens the PDF as the reader does: parse, labels, title and author, outline. */
  static async open(path: string): Promise<Ctx> {
    const bytes = new Uint8Array(readFileSync(path))
    const file = openNode(bytes)
    let pdf: PDFDocumentProxy
    try {
      pdf = await file.pdf
    } catch (error) {
      file.close()
      throw new Error(`It is not a PDF the reader opens: ${error instanceof Error ? error.message : String(error)}`, { cause: error })
    }
    const labels = printedLabels(await pdf.getPageLabels().catch(() => null), pdf.numPages)
      ?? (await inferLabels(pdf.numPages, (page) => readText(pdf, page)))
    const meta = (await pdf.getMetadata().catch(() => ({ info: {} }))).info as Record<string, unknown>
    const items = (await pdf.getOutline().catch(() => null)) as Item[] | null
    const outline = await readOutline(items, (dest) => goesTo(pdf, dest)).catch(() => [])
    return new Ctx(path, bytes, pdf, pdf.numPages, labels, { title: oneLine(meta.Title), author: oneLine(meta.Author) }, outline, file)
  }

  close() {
    this.file.close()
  }

  /** The size of page `page` (from 1) in points, as drawn. */
  async size(page: number): Promise<[number, number]> {
    let size = this.sizes.get(page)
    if (!size) {
      const view = (await this.pdf.getPage(page)).getViewport({ scale: 1 })
      this.sizes.set(page, (size = [view.width, view.height]))
    }
    return size
  }

  /** Page `page` (from 1)'s letters, as the reader reads them; cached. */
  async text(page: number): Promise<PageText> {
    let text = this.texts.get(page)
    if (!text) {
      text = await readText(this.pdf, page)
      if (process.env.PDF_OCR && !text.glyphs.some(glyph => glyph.text.trim())) {
        const source = await this.pdf.getPage(page)
        try {
          const scan = await scanPage(source, text)
          if (scan) {
            text = ocrText(scan.lines, text, measure)
            this.scans.set(page, scan)
          }
        } finally {
          source.cleanup()
        }
      }
      this.texts.set(page, text)
    }
    return text
  }
  async reopenedText(pdf: PDFDocumentProxy, page: number) {
    const native = await readText(pdf, page)
    const scan = this.scans.get(page)
    return scan ? ocrText(scan.lines, native, measure) : native
  }

  wordReference(page: number) {
    return this.scans.get(page)?.reference ?? this.truth(page)
  }

  async blocks(page: number): Promise<Blocks> {
    let blocks = this.blocked.get(page)
    if (!blocks) this.blocked.set(page, (blocks = Blocks.of((await this.text(page)).glyphs)))
    return blocks
  }
  async index(page: number): Promise<PageIndex> {
    let index = this.indexes.get(page)
    if (!index) this.indexes.set(page, (index = indexPage((await this.text(page)).glyphs)))
    return index
  }
  /** Poppler's reading of page `page` (from 1); undefined without pdftotext. */
  truth(page: number): PageTruth | undefined {
    if (!this.poppler) return
    if (!this.truths.has(page)) this.truths.set(page, readPage(this.path, page))
    return this.truths.get(page)
  }

  /** Pages (from 1) with running text to measure on: spread over the document, each with at least 120 words by poppler's count (30 for a slide deck), `SAMPLE` of them. Without poppler, pages whose glyphs number 500 or more. */
  async sample(): Promise<number[]> {
    if (this.sampled) return this.sampled
    const n = this.pages
    const spread = (count: number) => [...new Set(Array.from({ length: count }, (_, i) => 1 + Math.floor((i * n) / count)))]
    const enough = async (page: number, words: number) => {
      if (process.env.PDF_OCR) await this.text(page)
      const truth = this.wordReference(page)
      return truth ? wordCount(truth) >= words : (await this.text(page)).glyphs.length >= words * 5
    }
    for (const words of [120, 30]) {
      const found: number[] = []
      for (const page of spread(Math.min(SAMPLE * 4, n))) {
        if (await enough(page, words)) found.push(page)
        if (found.length === SAMPLE) break
      }
      if (found.length >= Math.min(SAMPLE, 3) || words === 30) return (this.sampled = found)
    }
    return (this.sampled = [])
  }

  /** Pages (from 1) to draw: the sampled pages, up to `most`, or, where none has text to sample (a scan), pages spread over the document. */
  async renderPages(most: number): Promise<number[]> {
    const sampled = await this.sample()
    if (sampled.length) return sampled.slice(0, most)
    const count = Math.min(most, 3, this.pages)
    return [...new Set(Array.from({ length: count }, (_, i) => 1 + Math.floor((i * this.pages) / Math.max(count, 1))))]
  }

  /** The pages `from` to `to` (from 0) that exist, as the selection code wants them. */
  async around(from: number, to: number): Promise<Map<number, Page>> {
    const pages = new Map<number, Page>()
    for (let page = Math.max(from, 0); page <= Math.min(to, this.pages - 1); page++) pages.set(page, { glyphs: (await this.text(page + 1)).glyphs, height: (await this.size(page + 1))[1], blocks: await this.blocks(page + 1) })
    return pages
  }
}

// What the checks compare as words.

/** The words of `text` as the checks compare them: folded (no accents, ligatures undone), split at anything that is not a letter or a digit, only those with a letter. */
export const words = (text: string): string[] =>
  fold(text)
    .split(/[^\p{L}\p{N}]+/u)
    .filter((word) => /\p{L}/u.test(word))
/** As `words`, without the one- and two-letter tokens: the pieces of a formula that poppler and the reader place differently. */
export const prose = (text: string): string[] => words(text).filter((word) => (word.match(/\p{L}/gu) ?? []).length >= 3)
/** A line's text with digits kept, folded and its spaces collapsed. */
export const plainLine = (text: string) => fold(text).split(/\s+/).filter(Boolean).join(' ')

/** The share of `theirs`' runs of `n` words that `ours` has too. */
export function gramAgreement(theirs: readonly string[], ours: readonly string[], n: number): number {
  const total = theirs.length - n + 1
  if (total <= 0) return 1
  const kept = new Set<string>()
  for (let at = 0; at + n <= ours.length; at++) kept.add(ours.slice(at, at + n).join(' '))
  let found = 0
  for (let at = 0; at < total; at++) if (kept.has(theirs.slice(at, at + n).join(' '))) found++
  return found / total
}

export const centre = (rect: Rect | readonly number[]): [number, number] => [(rect[0]! + rect[2]!) / 2, (rect[1]! + rect[3]!) / 2]
export const inside = (rect: Rect, [x, y]: readonly [number, number], slack: number) => x >= rect[0] - slack && x <= rect[2] + slack && y >= rect[1] - slack && y <= rect[3] + slack

/** The first and last glyph (in the order the page draws them) whose middle is in `rect`. */
export function glyphsInRect(glyphs: readonly Glyph[], rect: Rect): [number, number] | undefined {
  let found: [number, number] | undefined
  glyphs.forEach((glyph, n) => {
    if (glyph.text.trim() && inside(rect, centre(glyph.box), 1)) found = [found ? found[0] : n, n]
  })
  return found
}

/** How far from a page's top or bottom edge a running header, footer or page number may sit: a tenth of the page, and no more than 90 points. */
export const edgeBand = (height: number) => Math.min(height * 0.1, 90)

export const pagesText = (pages: readonly number[]) => pages.join(', ')
