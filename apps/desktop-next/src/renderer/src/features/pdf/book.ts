import * as pdfjs from 'pdfjs-dist'
import type { PDFLinkService, PDFViewer as Viewer } from 'pdfjs-dist/web/pdf_viewer.mjs'
import type { PDFDocumentProxy } from 'pdfjs-dist'
import commentIcon from 'pdfjs-dist/web/images/annotation-note.svg?inline'
import { createStore } from 'zustand'
import { DocText, type Leaf } from './read/anchor'
import { type Info, oneLine } from './read/citation'
import { countWords, findOn, type Matches, MOST, noMatches, query, stepped, withPages } from './read/find'
import { Blocks } from './read/blocks'
import { glyphAtOffset, type PageText } from './read/glyphs'
import { IndexPool } from './read/indexPool'
import { readHere } from './read/indexReader'
import { jumped, NO_TRAIL, type Trail, travelled } from './read/history'
import { type Labels, printedLabels } from './read/labels'
import { inferLabels } from './read/labelsInfer'
import { type Entry, type Item, readOutline, type Spot } from './read/outline'
import { fold, glyphsIn, indexPage, type PageIndex } from './read/pageIndex'
import { afterFirstPaint, marksByWindow, marksIdle } from './read/marks'
import { AROUND, inOrder, type Mark, NO_PAGE, ordered, type Page, runningLines, runsOn, type Span, textAcross } from './read/text'
import { between, fitted, type Pose, textBlock } from './read/textBlock'
import { Painter } from './read/painter'
import type { PageTheme } from './read/theme'
import { paint } from './read/paint'
import { SlowPages } from './read/slowPages'
import { Pace } from './read/pace'
import { lettered } from './read/letters'
import { drawnByCpu } from './read/drawnByCpu'
import { pageWindow } from './read/window'
import type { OcrLine } from '@shared/pdfOcr'
import { ocrText, scanLayer } from './read/ocrText'
import { recognize } from './read/recognize'
import { cachedIndex, cachedScan, saveIndex } from './cache'
import { keyOf, sourceIdentity } from './read/key'
import { cachedIdentity, saveIdentity } from './read/alias'
import type { PdfSource } from './source'
import { measure, openFailure, openPdf } from './file'
import { type Layout, type Reading, SCALES, within, type Zoom } from './reading'

// One open PDF: pdf.js's own viewer draws the pages, and this knows the rest: where the person is, what they
// selected, what they look for. Views read its state and call it. pdf.js never sees React, and React never its pages.

// pdf.js's own viewer takes the library from here.
;(globalThis as { pdfjsLib?: unknown }).pdfjsLib = pdfjs
const parts = import('pdfjs-dist/web/pdf_viewer.mjs')

/** pdf.js's scale is of a page at 96 pixels an inch; ours is pixels a point. */
const POINT = 0.75
/** Pixels for each of the page's own, while pages fly by. */
const SOFT = 1
/** Pages whose letters are held. Of the others only the words are. */
const HELD = 6
/** Notes need folded offsets after eviction. Find restores the original spelling before building snippets. */
const NO_SNIPPET = new Uint32Array()
/** How long a followed quote is marked. */
const FLASH = 2500
/** To a block of text and back. */
const GLIDE = 200
const LAYOUTS: Record<Layout, { scroll: number; spread: number }> = { continuous: { scroll: 0, spread: 0 }, book: { scroll: 0, spread: 2 }, one_page: { scroll: 3, spread: 0 } }

/** A page that is in view, in pixels from the top left of what scrolls. */
export interface Frame {
  page: number
  left: number
  top: number
  width: number
  height: number
  /** Pixels a point. */
  scale: number
}
export interface Selection {
  a: Mark
  b: Mark
}
export interface BookState {
  pages: number
  failed: boolean
  xfaDrawn?: boolean
  failure?: ReturnType<typeof openFailure> | 'xfa'
  /** The page in view, and how far down its first line is. */
  spot: Spot
  page: number
  scale: number
  zoom: Zoom
  layout: Layout
  theme: PageTheme
  labels: Labels
  info: Info
  outline: readonly Entry[]
  frames: readonly Frame[]
  trail: Trail
  selection?: Selection
  /** It is still being made. */
  choosing: boolean
  finding: boolean
  typed: string
  matches?: Matches
  /** Every page was read, and none has words: a scan. */
  noText: boolean
  scanning?: { done: number; total: number }
  /** Counts the pages whose letters came, so that what lies on them draws. */
  read: number
  /** What a followed quote shows on its page for a moment. `sure`: the words are there. */
  flash?: Flash
}
export interface Flash {
  page: number
  /** Its letters. Undefined: the page as a whole. */
  span?: Span
  sure: boolean
  n: number
}

const BLANK: BookState = { pages: 0, failed: false, spot: { page: 1, down: 0 }, page: 1, scale: 1, zoom: 'fit_width', layout: 'continuous', theme: 'light', labels: undefined, info: {}, outline: [], frames: [], trail: NO_TRAIL, choosing: false, finding: false, typed: '', noText: false, read: 0 }
/** Before a book is open. */
export const NO_BOOK = createStore<BookState>(() => BLANK)

interface Layer {
  render(options: object): Promise<void>
}
interface PageView {
  id: number
  renderingState: number
  destroy(): void
  div: HTMLElement
  canvas?: HTMLCanvasElement
  detailView?: { canvas?: HTMLCanvasElement } | null
  textLayer?: Layer | null
  annotationLayer?: Layer | null
  reset(options?: object): void
  scale: number
  outputScale?: { sx: number; sy: number }
  update(options: { scale: number }): void
}
interface Visible {
  views: { id: number }[]
}
interface Insides {
  _getVisiblePages(): Visible
}

export class Book {
  readonly store
  readonly host: HTMLDivElement
  private viewer?: Viewer
  private links?: PDFLinkService
  private pdf?: PDFDocumentProxy
  private readonly texts = new Map<number, PageText>()
  private readonly asked = new Map<number, Promise<PageText>>()
  readonly index: (PageIndex | undefined)[] = []
  private readonly painter = new Painter()
  private file?: ReturnType<typeof openPdf>
  private readonly watch: ResizeObserver
  private readonly off = new AbortController()
  private gone = false
  private pages?: HTMLElement
  /** Where to be once every page's size is known, unless the person scrolled. */
  private aim?: Spot
  private runs = new WeakMap<Element, Map<Node, number>>()

  /** What opened a locked file, while it is open: its text workers ask for it again. */
  private password?: string
  passwordForVisit() { return this.password }
  /** Of a file that a password opened, nothing goes to the disk: its words and pictures are not locked there. */
  get locked() {
    return this.password !== undefined
  }

  private keyed?: Promise<string>
  id?: string
  get key() {
    return (this.keyed ??= this.bytes instanceof Uint8Array ? keyOf(this.bytes) : this.identify(this.bytes))
  }

  private async identify(source: PdfSource) {
    const known = await cachedIdentity(source.sha256)
    if (known) {
      this.id = known.id
      return known.key
    }
    await this.marksReady
    await marksIdle()
    const identity = await sourceIdentity(source)
    this.id = identity.id
    if (!this.gone && !this.locked) void saveIdentity(source.sha256, identity).catch(() => {})
    return identity.key
  }

  constructor(host: HTMLDivElement, private bytes: Uint8Array | PdfSource, reading: Reading, password?: string) {
    this.host = host
    this.store = createStore<BookState>(() => ({ ...BLANK, spot: reading.spot, page: reading.spot.page, zoom: reading.zoom, layout: reading.mode, theme: reading.theme }))
    this.watch = new ResizeObserver(() => this.fit())
    if (!(bytes instanceof Uint8Array)) bytes.onError(() => {
      if (this.gone) return
      this.pool?.close()
      this.set({ failed: true, failure: 'unavailable' })
    })
    void this.open(reading, password)
  }

  get state() {
    return this.store.getState()
  }
  private set(change: Partial<BookState>) {
    if (!this.gone) this.store.setState(change)
  }

  private async open(reading: Reading, password?: string) {
    const { EventBus, PDFLinkService, PDFViewer, RenderingStates } = await parts
    if (this.gone) return
    // Under what the reader puts on the pages.
    const pages = document.createElement('div')
    this.host.prepend(pages)
    this.pages = pages
    pages.className = 'pdfViewer'
    const bus = new EventBus()
    const links = (this.links = new PDFLinkService({ eventBus: bus }))
    // A link inside the document is a jump: there is a way back.
    const go = links.goToDestination.bind(links)
    links.goToDestination = async (dest) => {
      const to = await this.goesTo(dest)
      if (to) this.jump(to)
      else await go(dest)
    }
    // pdf.js puts the name that the file gives a comment's icon after the path: after a #, it asks for nothing.
    const viewer = (this.viewer = new PDFViewer({ container: this.host, viewer: pages, eventBus: bus, linkService: links, enableHWA: false, removePageBorders: true, imageResourcesPath: `${commentIcon}#`, annotationMode: pdfjs.AnnotationMode.ENABLE_STORAGE, abortSignal: this.off.signal } as ConstructorParameters<typeof PDFViewer>[0]))
    links.setViewer(viewer)

    // Use the queue's direction for both decisions. It also knows about page turns and document ends.
    const queue = viewer.renderingQueue!
    const first = queue.getHighestPriority.bind(queue)
    let down = true
    const pace = (this.pace = new Pace(this.host, this.off.signal))
    const soft = new WeakSet<PageView>()
    /** A page that flies by gets a quarter of its pixels, and all of them when it can be read. */
    const sharpness = (view: PageView) => {
      if (view.renderingState !== RenderingStates.INITIAL || pace.fast === soft.has(view)) return view
      if (pace.fast) {
        const scale = new pdfjs.OutputScale()
        // Whole pixels of the page only: a fraction would move the pages under it.
        if (scale.sx <= SOFT || (view.outputScale && view.outputScale.sx < scale.sx)) return view
        scale.sx = scale.sy = SOFT
        view.outputScale = scale
        soft.add(view)
      } else {
        soft.delete(view)
        view.update({ scale: view.scale })
      }
      return view
    }
    const sharpen = () => {
      for (const view of viewer.getCachedPageViews() as Set<PageView>) {
        if (!soft.has(view) || view.renderingState !== RenderingStates.FINISHED) continue
        soft.delete(view)
        view.update({ scale: view.scale })
      }
      viewer.update()
    }
    this.sharpen = sharpen
    queue.getHighestPriority = (visible: Visible, views: PageView[], forward, extra, noDetail) => {
      down = forward
      const priority = first(visible, views, forward, extra, noDetail)
      if (priority) return sharpness(priority)
      const { ahead } = pageWindow(visible.views.map(({ id }) => id), forward, views.length)
      for (const page of ahead) {
        const view = views[page - 1]!
        if (view.renderingState !== RenderingStates.FINISHED) return sharpness(view)
      }
      return null
    }
    this.trim = (frames) => {
      if (!frames.length) return
      const { keep, ahead } = pageWindow(frames.map(({ page }) => page), down, viewer.pagesCount, this.state.layout === 'one_page' ? 0 : undefined)
      for (const view of viewer.getCachedPageViews() as Set<PageView>) {
        if (keep.has(view.id) || ahead.includes(view.id)) continue
        if (view.renderingState === RenderingStates.FINISHED || view.renderingState === RenderingStates.PAUSED) view.destroy()
      }
    }

    bus.on('pagesinit', () => {
      this.layOut()
      this.zoomTo(this.state.zoom)
      this.aim = within(reading.spot, viewer.pagesCount)
      this.place(this.aim)
      this.watch.observe(this.host)
      this.tellLaid()
    })
    bus.on('pagesloaded', () => {
      if (this.aim) this.place(this.aim)
      this.aim = undefined
      this.look()
    })
    bus.on('updateviewarea', () => this.look())
    bus.on('pagechanging', ({ pageNumber }: { pageNumber: number }) => this.set({ page: pageNumber }))
    bus.on('scalechanging', ({ scale }: { scale: number }) => {
      this.set({ scale })
      this.look()
    })
    // Letters in three colours for a flat screen's pixels would turn into fringes on other paper. pdf.js asks for its
    // context after this, and gets the first one made.
    const slow = new SlowPages(this.key, this.off.signal, () => this.state)
    const waits = new WeakSet<Layer>()
    /** Its words and links are thousands of elements a page, and most of what a fast scroll would leave behind. */
    const whenRead = (view: PageView, name: 'textLayer' | 'annotationLayer') => {
      const layer = view[name]
      if (!layer || waits.has(layer)) return
      waits.add(layer)
      const render = layer.render.bind(layer)
      layer.render = async (options) => {
        const settled = pace.settled()
        if (settled) {
          await settled
          if (this.gone || view[name] !== layer) {
            if (name === 'textLayer') throw new pdfjs.AbortException('The page is gone.')
            return
          }
        }
        return render(options)
      }
    }
    bus.on('pagerender', ({ source }: { source: PageView }) => {
      const { canvas } = source
      whenRead(source, 'textLayer')
      whenRead(source, 'annotationLayer')
      if (canvas) drawnByCpu(lettered(canvas), this.state.theme !== 'light')
      if (canvas && !this.locked && this.view(source.id) === source) slow.start(source)
    })
    // `source`: a page, or the part of one that is drawn sharp at a high zoom.
    bus.on('pagerendered', async ({ source, cssTransform, isDetailView, error }: { source: PageView; cssTransform?: boolean; isDetailView?: boolean; error?: unknown }) => {
      const { canvas } = source
      if (!canvas) return
      // pdf.js goes on to the next page once this one has its layers. They may wait.
      if (pace.fast) queue.renderHighestPriority(undefined as never)
      if (cssTransform) {
        if (!isDetailView) slow.finish(source, canvas, true)
        return
      }
      const { theme } = this.state
      if (theme !== 'light') {
        const current = () => !this.gone && source.canvas === canvas && this.state.theme === theme && !!canvas.width && !!canvas.height
        await this.painter.draw(canvas, theme, current)
        if (!current()) return
      }
      if (!isDetailView) slow.finish(source, canvas, !!error || soft.has(source))
      this.allowMarks?.(afterFirstPaint(this.openedAt))
      this.allowMarks = undefined
      canvas.dataset.themed = ''
      this.look()
    })
    // A press on the words is a press on the document: its keys go on working, and stay when the page is let go.
    bus.on('textlayerrendered', ({ source: { div } }: { source: PageView }) => div.querySelector('.textLayer')?.removeAttribute('tabindex'))
    bus.on('annotationlayerrendered', ({ source: { div } }: { source: PageView }) => {
      for (const mark of this.hidden) for (const one of div.querySelectorAll(`[data-annotation-id="${mark}"], [data-annotation-id="popup_${mark}"]`)) one.remove()
    })
    // The person took over.
    for (const kind of ['wheel', 'pointerdown', 'keydown'] as const) this.host.addEventListener(kind, () => (this.aim = undefined), { passive: true, capture: true, signal: this.off.signal })
    document.addEventListener('selectionchange', () => this.selected(), { signal: this.off.signal })
    // Where a drag's pointer is: the browser may end the selection in a note the pointer has not reached.
    this.host.addEventListener('pointermove', ({ buttons, clientX, clientY }) => {
      if (buttons) this.pointer = { x: clientX, y: clientY }
    }, { passive: true, signal: this.off.signal })

    await this.load(password)
  }

  unlock(password: string) {
    if (this.gone || (this.state.failure !== 'password' && this.state.failure !== 'wrong-password')) return
    this.set({ failed: false, failure: undefined })
    void this.load(password)
  }

  sendForm(port: MessagePort) {
    if (this.gone || this.state.failure !== 'xfa') return
    const bytes = this.bytes
    const send = (data: Uint8Array) => {
      if (!this.gone) port.postMessage({ data, password: this.password }, [data.buffer])
    }
    if (bytes instanceof Uint8Array) send(new Uint8Array(bytes))
    else void bytes.whole().then(send, () => {})
  }

  formResult(xfaDrawn: boolean) {
    if (!this.gone) this.set({ xfaDrawn })
  }

  private async load(password?: string) {
    let pdf: PDFDocumentProxy
    try {
      this.file = openPdf(this.bytes, { password })
      pdf = await this.file.pdf
    } catch (error) {
      if (this.gone) return
      this.file?.close()
      this.file = undefined
      if (this.state.failure === 'unavailable') return
      return this.set({ failed: true, failure: openFailure(error, this.bytes instanceof Uint8Array ? this.bytes : this.bytes.head) })
    }
    if (this.gone || this.state.failure === 'unavailable') return
    this.password = password
    this.pdf = pdf
    this.index.length = pdf.numPages
    this.viewer!.setDocument(pdf)
    this.links!.setDocument(pdf)
    this.set({ pages: pdf.numPages, failed: pdf.isPureXfa, failure: pdf.isPureXfa ? 'xfa' : undefined })
    this.tellOpen()
    // None of these may hold up reading, or stop it.
    void pdf
      .getPageLabels()
      .then(async (labels) => {
        const printed = printedLabels(labels, pdf.numPages)
        if (printed) return printed
        if (!(this.bytes instanceof Uint8Array)) await this.marksReady
        if (!this.gone) return inferLabels(pdf.numPages, (page) => this.letters(page))
      })
      .then((labels) => this.set({ labels }), () => {})
    void pdf.getMetadata().then(({ info }) => {
      const fields = info as Record<string, unknown>
      // With XFA rendering disabled, pdf.js only reports the form in metadata.
      if (!this.gone && !pdf.isPureXfa && fields.IsXFAPresent && !fields.IsAcroFormPresent) this.set({ failed: true, failure: 'xfa' })
      this.set({ info: { title: oneLine(fields.Title), author: oneLine(fields.Author) } })
    }, () => {})
    void pdf
      .getOutline()
      .then((items) => readOutline(items as Item[] | null, (dest) => this.goesTo(dest)))
      .then((outline) => this.set({ outline }), () => {})
  }

  close() {
    if (this.gone) return
    this.gone = true
    this.off.abort()
    this.allowMarks?.(Promise.resolve())
    this.painter.close()
    this.watch.disconnect()
    if (this.looking) cancelAnimationFrame(this.looking)
    clearTimeout(this.flashing)
    this.viewer?.setDocument(null)
    this.links?.setDocument(null)
    this.viewer?.cleanup()
    this.pool?.close()
    this.pool = undefined
    this.file?.close()
    this.pages?.remove()
    this.trim = undefined
    this.sharpen = undefined
    this.viewer = undefined
    this.links = undefined
    this.pdf = undefined
    this.file = undefined
    this.pages = undefined
    this.keyed = undefined
    if (!(this.bytes instanceof Uint8Array)) this.bytes.close()
    this.bytes = new Uint8Array()
    this.password = undefined
    this.waiting.clear()
    this.asked.clear()
    this.scans.clear()
    this.texts.clear()
    this.index.length = 0
  }

  // Where the person is.

  private view(page: number): PageView | undefined {
    return this.viewer?.getPageView(page - 1) as PageView | undefined
  }

  private trim?: (frames: Frame[]) => void
  private looking = 0
  private pace?: Pace

  /** Pages go by faster than one can read. */
  get flying() {
    return this.pace?.fast ?? false
  }
  private lookAgain?: Promise<void>
  private sharpen?: () => void
  /** Reads which pages are in view, once a frame. */
  private look() {
    this.looking ||= requestAnimationFrame(() => {
      this.looking = 0
      if (this.gone || !this.viewer?.pagesCount || !this.host.clientWidth) return
      const { host } = this
      const at = host.getBoundingClientRect()
      const frames = (this.viewer as unknown as Insides)._getVisiblePages().views.map(({ id }): Frame => {
        const box = this.view(id)!.div.getBoundingClientRect()
        return { page: id, left: box.left - at.left + host.scrollLeft, top: box.top - at.top + host.scrollTop, width: box.width, height: box.height, scale: this.viewer!.currentScale / POINT }
      })
      // The line that is read is at the top of the view. In a book the side of its spread that was asked for stays.
      const row = frames.filter((frame) => frame.top + frame.height > host.scrollTop + 1)
      const first = row.find((frame) => frame.page === this.state.spot.page && Math.abs(frame.top - row[0]!.top) < 1) ?? row[0]
      const spot = first && !this.aim ? { page: first.page, down: Math.min(Math.max((host.scrollTop - first.top) / first.height, 0), 1) } : this.state.spot
      const same = frames.length === this.state.frames.length && frames.every((frame, n) => (Object.keys(frame) as (keyof Frame)[]).every((key) => frame[key] === this.state.frames[n]![key]))
      this.trim?.(frames)
      this.set({ ...(!same && { frames }), ...((spot.page !== this.state.spot.page || spot.down !== this.state.spot.down) && { spot }) })
      const settled = this.pace?.settled()
      if (settled) {
        this.lookAgain ??= settled.then(() => {
          this.lookAgain = undefined
          this.sharpen?.()
          this.look()
        })
        return
      }
      for (const { page } of frames) {
        if (!this.texts.has(page)) void this.text(page).catch(() => {})
        else this.drawScan(page)
      }
      void this.scanPages()
    })
  }

  /** The place at the top of the view, `above` pixels lower. */
  private place(to: Spot, above = 0) {
    const viewer = this.viewer
    if (!viewer?.pagesCount) return
    const page = Math.min(Math.max(to.page, 1), viewer.pagesCount)
    viewer.currentPageNumber = page
    const box = this.view(page)!.div.getBoundingClientRect()
    const at = this.host.getBoundingClientRect()
    this.host.scrollTop += box.top - at.top + to.down * box.height - above
    if (box.left < at.left || box.right > at.right) this.host.scrollLeft += box.width > at.width ? (box.left > at.left ? box.left - at.left : 0) : box.left - at.left
    this.set({ spot: { page, down: to.down } })
    this.look()
  }

  /** Goes somewhere and keeps the way back. */
  jump(to: Spot, above = 0) {
    const from = this.state.spot
    this.aim = undefined
    this.place(to, above)
    this.set({ trail: jumped(this.state.trail, from) })
  }
  /** False when there is no way there: the key is then the window's. */
  travel(way: 'back' | 'forward'): boolean {
    const gone = travelled(this.state.trail, way, this.state.spot)
    if (!gone) return false
    this.place(gone.to)
    this.set({ trail: gone.trail })
    return true
  }
  /** One page on or back, or one spread: no jump. */
  turn(by: 1 | -1) {
    const { layout, page, pages } = this.state
    const first = layout === 'book' ? page - (page % 2) : page
    this.place({ page: Math.min(Math.max(first + by * (layout === 'book' ? 2 : 1), 1), pages), down: 0 })
  }

  async goesTo(dest: unknown): Promise<Spot | undefined> {
    const { pdf } = this
    if (!pdf) return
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

  // How it is shown. Each keeps the line that is read.

  private fit() {
    // Another tab of the pane is in front.
    if (!this.host.clientWidth) return
    const { zoom } = this.state
    if (this.viewer?.pagesCount && typeof zoom === 'string') this.zoomTo(zoom)
    this.look()
  }
  zoomTo(zoom: Zoom) {
    this.set({ zoom })
    if (!this.viewer?.pagesCount) return
    const at = this.aim ?? this.state.spot
    if (typeof zoom === 'string') this.viewer.currentScaleValue = zoom === 'fit_width' ? 'page-width' : 'page-fit'
    else this.viewer.currentScale = zoom.scale * POINT
    this.place(at)
  }
  /** `origin`: the point of the window that stays where it is. Else the middle of the view does. */
  zoomBy(factor: number, origin?: readonly [number, number]) {
    const box = this.host.getBoundingClientRect()
    const here = this.poseAt(...(origin ?? [box.left + box.width / 2, box.top + box.height / 2]))
    if (!here) return
    this.glide++
    this.pose({ ...here, scale: here.scale * factor }, origin && 200)
    this.set({ zoom: { scale: this.viewer!.currentScale / POINT } })
  }
  /** The point of a page that is at a point of the window, or nearest to it. */
  private poseAt(x: number, y: number): Pose | undefined {
    if (!this.viewer?.pagesCount) return
    const views = (this.viewer as unknown as Insides)._getVisiblePages().views.map(({ id }) => ({ id, box: this.view(id)!.div.getBoundingClientRect() }))
    const away = ({ box }: (typeof views)[number]) => Math.hypot(Math.max(box.left - x, x - box.right, 0), Math.max(box.top - y, y - box.bottom, 0))
    if (!views.length) return
    const { id, box } = views.reduce((a, b) => (away(b) < away(a) ? b : a))
    const view = this.host.getBoundingClientRect()
    const scale = this.viewer.currentScale / POINT
    return { page: id, scale, at: [(x - box.left) / scale, (y - box.top) / scale], shown: [x - view.left, y - view.top] }
  }
  private pose({ page, scale, at, shown }: Pose, drawingDelay = 0) {
    const viewer = this.viewer!
    this.aim = undefined
    viewer.updateScale({ drawingDelay, scaleFactor: (Math.min(Math.max(scale, SCALES.least), SCALES.most) * POINT) / viewer.currentScale })
    const now = viewer.currentScale / POINT
    const box = this.view(page)!.div.getBoundingClientRect()
    const view = this.host.getBoundingClientRect()
    this.host.scrollLeft += box.left + at[0] * now - view.left - shown[0]
    this.host.scrollTop += box.top + at[1] * now - view.top - shown[1]
    this.look()
  }
  private glide = 0
  private fitted?: { zoom: Zoom; from: Pose; scale: number }
  /** Zooms to the text at a point of the window, or back to what was before. */
  async zoomToText(x: number, y: number) {
    const here = this.poseAt(x, y)
    if (!here) return
    const back = this.fitted && Math.abs(here.scale / this.fitted.scale - 1) < 0.03 ? this.fitted : undefined
    this.fitted = undefined
    let to = back?.from
    if (!to) {
      const { glyphs } = await this.text(here.page).catch(() => ({ glyphs: [] }))
      if (this.gone) return
      to = fitted(here, textBlock(glyphs, ...here.at), [this.host.clientWidth, this.host.clientHeight])
    }
    // The way back starts from what of its page is in view now.
    const from = to.page === here.page ? { ...here, at: to.at, shown: this.shownAt(to) } : to
    const turn = ++this.glide
    const start = performance.now()
    const time = matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : GLIDE
    for (let t = 0; t < 1; ) {
      await new Promise(requestAnimationFrame)
      if (this.gone || turn !== this.glide) return
      t = time ? Math.min((performance.now() - start) / time, 1) : 1
      this.pose(between(from, to, 1 - (1 - t) ** 3), t < 1 ? 200 : 0)
    }
    const scale = this.viewer!.currentScale / POINT
    if (back) this.zoomed(back.zoom)
    else {
      this.fitted = { zoom: this.state.zoom, from: { ...here }, scale }
      this.set({ zoom: { scale } })
    }
  }
  /** Where a point of a page is in the view now. */
  private shownAt({ page, at }: Pose): [number, number] {
    const box = this.view(page)!.div.getBoundingClientRect()
    const view = this.host.getBoundingClientRect()
    const scale = this.viewer!.currentScale / POINT
    return [box.left + at[0] * scale - view.left, box.top + at[1] * scale - view.top]
  }
  /** A fit is a fit again, without a move. */
  private zoomed(zoom: Zoom) {
    this.set({ zoom })
    if (typeof zoom === 'string') this.zoomTo(zoom)
  }
  layOutAs(layout: Layout) {
    const at = this.state.spot
    this.set({ layout })
    this.layOut()
    if (typeof this.state.zoom === 'string') this.zoomTo(this.state.zoom)
    this.place(at)
  }
  private layOut() {
    if (!this.viewer?.pagesCount) return
    const { scroll, spread } = LAYOUTS[this.state.layout]
    if (this.viewer.spreadMode !== spread) this.viewer.spreadMode = spread
    if (this.viewer.scrollMode !== scroll) this.viewer.scrollMode = scroll
  }
  paper(theme: PageTheme) {
    if (theme === this.state.theme) return
    this.set({ theme })
    this.redraw()
  }
  /** Pages in view, and the rest when they are. */
  private redraw() {
    for (const view of (this.viewer?.getCachedPageViews() ?? []) as Set<PageView>) view.reset()
    this.viewer?.update()
  }

  private readonly openedAt = performance.now()
  private allowMarks?: (ready: Promise<void>) => void
  private readonly marksReady = new Promise<void>((done) => (this.allowMarks = done))

  /** Marks that the file has from other apps. */
  async *marks() {
    await this.marksReady
    await marksIdle()
    if (!this.pdf || this.gone) return
    const { frames, page } = this.state
    try {
      yield* marksByWindow(this.pdf, () => this.gone, frames.length ? frames.map((frame) => frame.page) : [page],
        // One page can keep the worker that draws them all for a second.
        () => this.pace?.settled())
    } catch (error) {
      // Closing the document rejects any pending page request.
      if (!this.gone) throw error
    }
  }
  private hidden: readonly string[] = []
  /** Those that are notes here now are drawn once. */
  hide(marks: readonly string[]) {
    if (!this.pdf || this.hidden.join() === marks.join()) return
    const before = this.hidden
    this.hidden = marks
    for (const mark of before) this.pdf.annotationStorage.remove(mark)
    for (const mark of marks) this.pdf.annotationStorage.setValue(mark, { noView: true })
    this.redraw()
  }

  // Its words.

  /** A page's letters. Asked twice, read once. */
  text(page: number): Promise<PageText> {
    const held = this.texts.get(page)
    if (held) {
      this.texts.delete(page)
      this.texts.set(page, held)
      return Promise.resolve(held)
    }
    let asked = this.asked.get(page)
    if (!asked) {
      asked = this.readPage(page).finally(() => this.asked.delete(page))
      this.asked.set(page, asked)
    }
    return asked
  }
  private pool?: IndexPool
  private get reader() {
    if (!this.pdf || this.gone) throw new Error('The PDF is not open.')
    return (this.pool ??= new IndexPool(this.bytes, this.pdf.numPages, undefined, this.password))
  }

  /** Pages come one or two at a time: the document that draws them reads them too. A worker of its own costs 150 MB. */
  private read(number: number) {
    if (this.indexing) return this.reader.page(number)
    if (!this.pdf || this.gone) throw new Error('The PDF is not open.')
    return readHere(this.pdf, number, measure)
  }

  /** Read a sample without evicting pages in view or changing the read count. */
  private async letters(number: number): Promise<PageText> {
    return (await this.read(number)).text
  }

  private async readPage(number: number): Promise<PageText> {
    const { text: native, index: fresh } = await this.read(number)
    let text = native
    if (fresh.scan && !this.gone) {
      // A complete disk index can arrive before the page's selection geometry.
      if (!this.scans.has(number) && this.index[number - 1]?.folded && !this.locked) {
        const lines = await cachedScan(await this.key, number)
        if (lines && !this.gone) this.scans.set(number, lines)
      }
      const lines = this.scans.get(number)
      if (lines) text = ocrText(lines, native, measure)
    }
    if (this.gone) return text
    this.texts.set(number, text)
    const index = this.index[number - 1]
    if (!index || index.textStarts === NO_SNIPPET || fresh.scan) this.index[number - 1] = text === native ? fresh : indexPage(text.glyphs)
    for (const old of this.texts.keys()) {
      if (this.texts.size <= HELD) break
      if (this.state.frames.some((frame) => frame.page === old)) continue
      this.texts.delete(old)
      this.trimIndex(old - 1)
    }
    this.set({ read: this.state.read + 1 })
    if (fresh.scan) {
      this.drawScan(number)
      void this.scanPages()
    }
    return text
  }
  held = (page: number) => this.texts.get(page)

  private readonly scans = new Map<number, OcrLine[]>()
  visibleScans() {
    return [...this.scans].filter(([page]) => this.state.frames.some(frame => frame.page === page))
  }
  restoreScans(lines: [number, OcrLine[]][]) {
    for (const [page, words] of lines) this.scans.set(page, words)
  }
  /** The letters of the pages in view: what is marked on them draws at once with them. */
  visibleTexts() {
    return this.state.frames.flatMap(({ page }): [number, PageText][] => {
      const text = this.texts.get(page)
      return text && !this.index[page - 1]?.scan ? [[page, text]] : []
    })
  }
  restoreTexts(texts: [number, PageText][]) {
    for (const [page, text] of texts) {
      this.texts.set(page, text)
      this.index[page - 1] = indexPage(text.glyphs)
    }
  }
  get recognizing() { return !!this.scanning }
  private scanning?: Promise<void>
  private unavailable = false
  private readonly failedScans = new Set<number>()

  private drawScan(page: number) {
    if (!this.scans.has(page) || !this.state.frames.some(frame => frame.page === page)) return
    const view = this.view(page)
    const text = this.texts.get(page)
    if (view?.canvas?.dataset.themed !== undefined && text) scanLayer(view.div, text, measure)
  }

  private lookingForWords() {
    return this.state.finding || !!this.wanted || this.waiting.size > 0
  }

  private nextScan() {
    if (this.gone || this.unavailable || this.state.failure) return
    const ready = (page: number) => this.index[page - 1]?.scan && !this.failedScans.has(page)
    for (const { page } of this.state.frames) {
      if (ready(page) && this.view(page)?.canvas?.dataset.themed !== undefined) return page
    }
    if (!this.state.scanning || !this.lookingForWords()) return
    for (let i = 0; i < this.state.pages; i++) {
      const page = (this.state.page - 1 + i) % this.state.pages + 1
      if (ready(page) && !this.state.frames.some(frame => frame.page === page)) return page
    }
  }

  private scanPages() {
    if (!this.scanning && this.nextScan()) this.scanning = this.scanNext().finally(() => { this.scanning = undefined })
    return this.scanning
  }

  private async scanNext() {
    while (this.pdf && this.nextScan()) {
      await marksIdle()
      const page = this.nextScan()
      if (!page) return
      const size = this.index[page - 1]!.scan!
      try {
        const key = await this.key
        if (this.gone) return
        const lines = await recognize(this.pdf, key, page, this.locked, () => this.nextScan() === page)
        if (this.gone) return
        if (lines === undefined) continue
        if (lines === null) {
          this.unavailable = true
          return
        }
        this.scans.set(page, lines)
        const text = ocrText(lines, size, measure)
        this.index[page - 1] = indexPage(text.glyphs)
        if (this.texts.has(page)) this.texts.set(page, text)
        this.drawScan(page)
        const progress = this.state.scanning
        this.set({ read: this.state.read + 1, scanning: progress && { ...progress, done: progress.done + 1 } })
        this.searchOn([page - 1])
        this.notifyReaders()
      } catch {
        this.failedScans.add(page)
      }
    }
  }

  private indexing = false
  private trimIndex(at: number) {
    if (this.indexing || this.state.finding || this.wanted || this.texts.has(at + 1)) return
    const page = this.index[at]
    if (!page || page.textStarts === NO_SNIPPET) return
    this.index[at] = { ...page, text: '', textStarts: NO_SNIPPET }
    this.reading = undefined
  }

  /** Read the pages nearest the current page first. */
  readAll(each?: () => boolean | void): Promise<void> {
    if (each) this.waiting.add(each)
    return (this.reading ??= this.opened.then(async () => {
      this.indexing = true
      try {
        await this.readEach()
      } catch (error) {
        if (!this.gone && this.state.failure !== 'unavailable') throw error
      } finally {
        this.indexing = false
        this.index.forEach((_, at) => this.trimIndex(at))
      }
    }))
  }
  /** Once the file's pages can be asked for. Never, for one that does not open. */
  private tellOpen!: () => void
  readonly opened = new Promise<void>((done) => (this.tellOpen = done))
  private readonly waiting = new Set<() => boolean | void>()
  private notifyReaders() {
    for (const each of this.waiting) if (each() === false) this.waiting.delete(each)
  }
  private reading?: Promise<void>
  private async readEach() {
    if (!this.pdf) return
    const pages = this.pdf.numPages
    if (!(this.bytes instanceof Uint8Array)) {
      await this.marksReady
      await marksIdle()
      if (this.gone) return
    }
    const key = await this.key
    if (this.gone) return
    const cached = this.locked ? null : await cachedIndex(key)
    if (this.gone) return
    const complete = cached?.length === pages && cached.every(Boolean)
    if (complete) {
      for (let at = 0; at < pages; at++) {
        // A page can already be waiting for its selection layer when the saved index arrives.
        if (!this.index[at]?.scan) this.index[at] = cached[at]
      }
      this.searchOn(cached.map((_, at) => at))
      this.notifyReaders()
    } else {
      await this.readMissing(pages)
    }
    const total = this.index.filter(index => index?.scan).length
    if (total && this.lookingForWords() && !this.unavailable) {
      if (this.state.frames.length && this.allowMarks) await this.marksReady
      if (this.gone) return
      this.set({ scanning: { done: 0, total } })
      await this.scanPages()
      this.set({ scanning: undefined })
    }
    this.waiting.clear()
    if (this.gone) return
    const pending = this.index.flatMap((page, at) => page?.scan ? [at] : [])
    if (!pending.length && !this.locked && !complete) void saveIndex(key, this.index)
    if (pending.length) {
      this.searchOn(pending)
      this.reading = undefined
    }
    this.set({ noText: (!pending.length || this.unavailable) && this.index.every(page => !page?.folded.trim()) })
  }

  private async readMissing(pages: number) {
    let since = performance.now()
    let found: number[] = []
    let remaining = pages
    await this.reader.all(this.state.page, (n, index) => {
      if (this.gone) return
      const lines = index.scan && this.scans.get(n)
      this.index[n - 1] = lines && index.scan ? indexPage(ocrText(lines, index.scan, measure).glyphs) : index
      found.push(n - 1)
      if (--remaining && performance.now() - since < 60) return
      this.searchOn(found)
      this.notifyReaders()
      found = []
      since = performance.now()
    }, (n) => {
      const held = this.index[n - 1]
      return held?.textStarts === NO_SNIPPET ? undefined : held
    })
  }

  /** A page's words as passages are found in them, once it was read. */
  leaf(page: number): Leaf | undefined {
    const index = this.index[page - 1]
    return index && !index.scan ? { text: index.folded, lead: index.lead } : undefined
  }
  whole = () => new DocText(Array.from({ length: this.state.pages }, (_, n) => this.leaf(n + 1)))

  // Find.

  private wanted?: string
  find(typed: string) {
    this.stays = false
    this.wanted = query(typed)
    this.set({ typed, matches: this.wanted ? noMatches(this.state.pages, this.state.page - 1) : undefined })
    if (!this.wanted) return
    void this.readAll()
    this.searchOn(this.index.flatMap((page, at) => (page ? [at] : [])))
  }
  private searchOn(pages: readonly number[]) {
    const { matches } = this.state
    if (!this.wanted || !matches || !pages.length) return
    let room = MOST + 1
    const found = [...pages].sort((a, b) => a - b).flatMap((page) => {
      const index = this.index[page]
      if (!index || (index.scan && !this.unavailable && !this.failedScans.has(page + 1)) || index.textStarts === NO_SNIPPET || matches.searched[page]) return []
      const hits = findOn(page, index, this.wanted!, room)
      room -= hits.length
      return [{ page, hits }]
    })
    const next = withPages(matches, found)
    this.set({ matches: next })
    if (matches.current < 0 && next.current >= 0 && !this.stays) void this.show(next, true)
  }
  step(by: 1 | -1) {
    const { matches } = this.state
    if (matches?.hits.length) this.pick(stepped(matches, by).current)
  }
  pick(current: number) {
    const { matches } = this.state
    if (!matches?.hits[current]) return
    const next = { ...matches, current }
    this.set({ matches: next })
    void this.show(next, false)
  }
  private found = false
  /** Brings a match a third down the view, unless it is in sight already. The first one of a search is a jump. */
  private async show({ hits, current }: Matches, first: boolean) {
    const hit = hits[current]!
    const text = await this.text(hit.page + 1).catch(() => undefined)
    const box = text?.glyphs[hit.first]?.box
    if (!box || this.state.matches?.hits[this.state.matches.current] !== hit) return
    const frame = this.state.frames.find((one) => one.page === hit.page + 1)
    // The bar and its list lie over the top.
    const bar = this.host.parentElement?.querySelector('[data-pdf-find]')?.getBoundingClientRect().height ?? 0
    if (frame) {
      const y = frame.top + box[1] * frame.scale - this.host.scrollTop
      if (y > bar + 16 && y < this.host.clientHeight - 40) return
    }
    const to = { page: hit.page + 1, down: box[1] / text.height }
    const above = Math.max(this.host.clientHeight / 3, bar + 24)
    if (first && !this.found) this.jump(to, above)
    else this.place(to, above)
    this.found = true
  }
  /** What is in the field, ahead of the search for it. */
  typing?: string
  type = (words: string) => void (this.typing = words)
  /** The field takes the cursor when it opens. */
  asksCursor = true
  openFind() {
    this.set({ finding: true })
    void this.readAll()
    if (this.state.typed) this.find(this.state.typed)
  }
  /** The search of this file as it was before. `there`: its match was shown, so the pages stay where they are read. */
  private stays = false
  findAgain(typed: string, there: boolean) {
    this.set({ finding: true })
    void this.readAll()
    if (typed) this.find(typed)
    this.stays = there
  }
  /** The words stay for the next time. */
  closeFind() {
    this.wanted = undefined
    this.found = false
    this.asksCursor = true
    this.typing = undefined
    this.set({ finding: false, matches: undefined })
    this.index.forEach((_, at) => this.trimIndex(at))
  }
  get countWords() {
    const { matches, noText } = this.state
    return noText ? 'This PDF has no searchable text' : matches ? countWords(matches) : ''
  }

  // A quote of an answer (nexus #2969).

  private tellLaid!: () => void
  private readonly laid = new Promise<void>((done) => (this.tellLaid = done))
  private flashes = 0
  private flashing?: ReturnType<typeof setTimeout>
  /** Goes to the page and shows the words there for a moment; where they are not as they are, the nearest, or the page. */
  async showQuote(page: number, words: string, sure: boolean) {
    await this.laid
    if (this.gone || !(page >= 1 && page <= this.state.pages)) return
    const text = await this.text(page).catch(() => undefined)
    if (this.gone) return
    const index = this.index[page - 1]
    const exact = fold(words).split(/\s+/).filter(Boolean).join(' ')
    const doc = index && new DocText([{ text: index.folded, lead: index.lead }], page)
    const at = exact && doc ? doc.locate({ quote: { exact, prefix: '', suffix: '' }, position: { page, start: 0 } }) : undefined
    const span = at && glyphsIn(index!, at.start[1], at.end[1])
    const box = span && text?.glyphs[span[0]]?.box
    this.jump({ page, down: box ? box[1] / text!.height : 0 }, box ? this.host.clientHeight / 3 : 0)
    clearTimeout(this.flashing)
    this.set({ flash: { page, span, sure, n: ++this.flashes } })
    this.flashing = setTimeout(() => this.set({ flash: undefined }), FLASH)
  }

  // The selection. The browser's own, read as letters, so that it holds when its page is no longer drawn.

  async linkAt(link: Element): Promise<{ url: string } | { to: Spot } | undefined> {
    const id = link.closest<HTMLElement>('[data-annotation-id]')?.dataset.annotationId
    const page = Number(link.closest<HTMLElement>('.page')?.dataset.pageNumber)
    if (!id || !page || !this.pdf) return
    const all = (await (await this.pdf.getPage(page)).getAnnotations()) as { id: string; url?: string; dest?: unknown }[]
    const one = all.find((annotation) => annotation.id === id)
    if (one?.url) return { url: one.url }
    const to = one?.dest ? await this.goesTo(one.dest) : undefined
    return to && { to }
  }

  /** A pointer or a key that may change it is down. */
  select(on: boolean) {
    if (on) this.pointer = undefined
    this.set({ choosing: on })
  }
  private selected() {
    const now = document.getSelection()
    if (!this.state.choosing || !now?.anchorNode || !now.focusNode || !this.host.contains(now.focusNode)) return
    const dom = this.markOf(now.focusNode, now.focusOffset)
    // Far from where it started, that page may be gone.
    const a = this.markOf(now.anchorNode, now.anchorOffset) ?? this.state.selection?.a
    if (!a || !dom) return
    const b = this.dragEnd(a, dom)
    const [from, to] = ordered(a, b, this.pageOf)
    const empty = now.isCollapsed || (from.page === to.page && from.glyph === to.glyph)
    // Compare the edge lines while dragging, even when only one page is visible.
    if (!empty && this.state.selection?.b.page !== b.page) {
      for (let n = Math.max(0, b.page - AROUND); n <= Math.min(this.state.pages - 1, b.page + AROUND); n++) {
        if (!this.texts.has(n + 1)) void this.text(n + 1).catch(() => {})
      }
    }
    this.set({ selection: empty ? undefined : { a, b } })
  }
  private pointer?: { x: number; y: number }
  /** A drag's end on the page of its start: not in a note or caption beside the text that the pointer has not reached. */
  private dragEnd(a: Mark, b: Mark): Mark {
    const text = a.page === b.page ? this.texts.get(b.page + 1) : undefined
    const frame = this.state.frames.find((one) => one.page === b.page + 1)
    if (!text || !frame || !this.pointer) return b
    const at = this.host.getBoundingClientRect()
    const x = (this.pointer.x - at.left + this.host.scrollLeft - frame.left) / frame.scale
    const y = (this.pointer.y - at.top + this.host.scrollTop - frame.top) / frame.scale
    return { page: b.page, glyph: this.blocksOf(text).dragEnd(text.glyphs, a.glyph, b.glyph, x, y) }
  }
  private readonly blocked = new WeakMap<PageText, Blocks>()
  /** A page's blocks in reading order, made once for its letters. */
  blocksOf(text: PageText): Blocks {
    let blocks = this.blocked.get(text)
    if (!blocks) this.blocked.set(text, (blocks = Blocks.of(text.glyphs)))
    return blocks
  }
  /** A held page (from 0) as the selection reads it. */
  pageOf = (page: number): Page => {
    const text = this.texts.get(page + 1)
    return text ? { glyphs: text.glyphs, height: text.height, blocks: this.blocksOf(text) } : NO_PAGE
  }
  private readonly heads = new WeakMap<PageText, { read: number; spans: Span[] }>()
  /** Reuse the matches as the pointer moves, until another page arrives. */
  selectionRuns(from: Mark, to: Mark, at: number): Span[] {
    const text = this.texts.get(at + 1)
    if (!text || at < from.page || at > to.page) return []
    const { read } = this.state
    let heads = this.heads.get(text)
    if (heads?.read !== read) {
      heads = { read, spans: runningLines(at, this.pageOf) }
      this.heads.set(text, heads)
    }
    return runsOn(from, to, at, this.pageOf(at), heads.spans)
  }
  /** The letter that a place of the text layer is before. */
  private markOf(node: Node, offset: number): Mark | undefined {
    const layer = (node instanceof Element ? node : node.parentElement)?.closest('.textLayer')
    const page = Number(layer?.closest<HTMLElement>('.page')?.dataset.pageNumber)
    const text = this.texts.get(page)
    if (!layer || !text) return
    let runs = this.runs.get(layer)
    if (!runs) this.runs.set(layer, (runs = new Map([...layer.querySelectorAll('span[role=presentation]')].map((span, n) => [span as Node, n]))))
    const span = node instanceof Element ? node : node.parentElement!
    const own = runs.get(span)
    if (own !== undefined) return { page: page - 1, glyph: glyphAtOffset(text, own, node instanceof Element && offset ? Infinity : offset) }
    // Between spans: the first one after this place.
    const at = node.childNodes[offset] ?? node
    for (const [one, n] of runs) if (at.compareDocumentPosition(one) & (Node.DOCUMENT_POSITION_FOLLOWING | Node.DOCUMENT_POSITION_CONTAINED_BY) || one === at) return { page: page - 1, glyph: text.runs[n]!.first }
    return { page: page - 1, glyph: text.glyphs.length }
  }
  clearSelection() {
    if (this.state.selection) this.set({ selection: undefined })
    if (this.host.contains(document.getSelection()?.anchorNode ?? null)) document.getSelection()?.removeAllRanges()
  }
  selectAll() {
    this.set({ selection: { a: { page: 0, glyph: 0 }, b: { page: this.state.pages - 1, glyph: Infinity } } })
  }
  /** The selection's first and last letter: an end is before a letter, so the last one is the one ahead of it. */
  static ends({ a, b }: Selection, page?: (page: number) => Page): [Mark, Mark] {
    // On one page with blocks, the ends are in the blocks' reading order.
    const [from, to] = page ? ordered(a, b, page) : inOrder(a, b)
    return to.glyph > 0 ? [from, { page: to.page, glyph: to.glyph - 1 }] : [from, { page: Math.max(to.page - 1, from.page), glyph: Infinity }]
  }
  /** Its words, or a promise of them while a page is still to be read. Never a part of them. */
  words(selection: Selection): string | Promise<string> {
    const [from, to] = Book.ends(selection, this.pageOf)
    const first = Math.max(from.page - AROUND, 0)
    const last = Math.min(to.page + AROUND, this.state.pages - 1)
    const numbers = Array.from({ length: last - first + 1 }, (_, n) => first + n)
    const read = (texts: Map<number, PageText>) =>
      textAcross(from, to, (page) => {
        const text = texts.get(page)
        return text ? { glyphs: text.glyphs, height: text.height, blocks: this.blocksOf(text) } : NO_PAGE
      })
    const held = new Map(numbers.flatMap((page) => (this.texts.has(page + 1) ? [[page, this.texts.get(page + 1)!] as const] : [])))
    if (held.size === numbers.length) return read(held)
    return (async () => {
      for (const page of numbers) {
        if (held.has(page)) continue
        try {
          held.set(page, await this.text(page + 1))
        } catch (error) {
          if (page >= from.page && page <= to.page) throw error
        }
      }
      return read(held)
    })()
  }

  /** Draws `band` of a page, in points, for a preview. */
  async draw(number: number, band: readonly [number, number, number, number], scale: number, canvas: HTMLCanvasElement, signal: AbortSignal) {
    const page = await this.pdf?.getPage(number)
    if (!page || signal.aborted) return
    const sharp = scale * (window.devicePixelRatio || 1)
    const sheet = lettered(document.createElement('canvas'))
    sheet.width = Math.round((band[2] - band[0]) * sharp)
    sheet.height = Math.round((band[3] - band[1]) * sharp)
    const task = page.render({ canvas: sheet, viewport: page.getViewport({ scale: sharp, offsetX: -band[0] * sharp, offsetY: -band[1] * sharp }) })
    signal.addEventListener('abort', () => task.cancel(), { once: true })
    await task.promise
    canvas.width = sheet.width
    canvas.height = sheet.height
    canvas.getContext('2d', { alpha: false, willReadFrequently: true })?.drawImage(sheet, 0, 0)
    sheet.width = sheet.height = 0
    paint(canvas, this.state.theme)
  }
}
