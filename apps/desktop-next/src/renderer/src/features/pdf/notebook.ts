import { bounded, type Card, type Hue, MOST_NOTES, CARD_SIZE, newCard, type Note, noteOf, type Pair, type Passage, PEN_WIDTH, pointsOf, MOST_POINTS } from '@shared/pdfNotes'
import { createStore } from 'zustand'
import { call } from '@/services/platform'
import { Book, type Selection } from './book'
import type { Written } from './copy'
import { DocText, type Located } from './read/anchor'
import { cardPlace } from './read/cardPlace'
import { LEAST_STEP, REACH, Stroke, touches } from './read/ink'
import type { Box } from './read/glyphs'
import { cachedMarks, saveMarks } from './cache'
import type { PdfSource } from './source'
import { idOf, keyOf, sourceIdentity } from './read/key'
import { fileChanged, finishNotes, mergeNotes, readFailed, readNotes, retryAfter, takeNotes } from './noteSaving'
import { inPageOrder, pointOf } from './read/notesList'
import { glyphsUnder, type OtherMark, sameNote } from './read/marks'
import { foldedRange, foldedStart, glyphsIn } from './read/pageIndex'
import { spanBoxes } from './read/blocks'
import type { Mark } from './read/text'

// The notes of an open PDF: highlights, cards on the pages and off them, drawings. A passage is kept by its words, and
// found again when the file opens; one that is found nowhere keeps its words in the list. The rules are the desktop app's
// (nexus #2796 to #2901).

/** The letters of a passage on one page, from 1. */
export interface Part {
  page: number
  first: number
  last: number
}
export type Tool = 'note' | 'pen' | 'eraser'
/** What is drawn on: a page, or a card of it. Its top left in points of the page. */
export interface Target {
  page: number
  card?: string
  corner: Pair
}
export interface NotebookState {
  ready: boolean
  notes: readonly Note[]
  /** Where each passage is now. */
  places: ReadonlyMap<string, readonly Part[]>
  /** Passages whose words are not in the file any more. */
  lost: ReadonlySet<string>
  selected?: string
  editing?: string
  tool?: Tool
  /** What the pen draws now. */
  stroke?: Target & { width: number; points: readonly Pair[] }
  /** Marks of other apps that can become notes. */
  offered?: readonly OtherMark[]
  /** The colour used last. */
  hue: Hue
  /** False: an administrator allows no saving here, or the disk does not take it. */
  saved: boolean
  undo: number
  redo: number
}

const SAVE_AFTER = 1000
const UNDONE = 100
const now = () => Math.floor(Date.now() / 1000)

const withStrokes = (note: Note, change: (strokes: readonly (readonly Pair[])[]) => readonly (readonly Pair[])[]): Note =>
  note.kind.kind === 'ink'
    ? { ...note, edited: now(), kind: { ...note.kind, ink: { ...note.kind.ink, strokes: change(note.kind.ink.strokes) } } }
    : note.card
      ? { ...note, edited: now(), card: { ...note.card, ink: { ...note.card.ink, strokes: change(note.card.ink.strokes) } } }
      : note

function afterClose(bytes: Uint8Array | PdfSource, file: string) {
  if (bytes instanceof Uint8Array) return async () => ({ key: await keyOf(bytes), id: idOf(bytes), file })
  const reopen = bytes.independent()
  return async () => {
    const source = reopen()
    try { return { ...await sourceIdentity(source), file } } finally { source.close() }
  }
}

export class Notebook {
  private readonly identify: ReturnType<typeof afterClose>
  readonly store = createStore<NotebookState>(() => ({ ready: false, notes: [], places: new Map(), lost: new Set(), hue: 'apricot', saved: true, undo: 0, redo: 0 }))
  private of?: { key: string; id?: string; file: string }
  private timer?: ReturnType<typeof setTimeout>
  private past: (readonly Note[])[] = []
  private future: (readonly Note[])[] = []
  /** What the last change was of: typing in one card is one step back. */
  private last?: string
  private gone = false
  private opening?: ReturnType<typeof setTimeout>

  constructor(
    readonly book: Book,
    readonly bytes: Uint8Array | PdfSource,
    private readonly file: string,
    /** It was open a moment ago: nothing waits for its pages. */
    again = false,
  ) {
    // The pages come first.
    this.identify = afterClose(bytes, file)
    if (again) void this.open()
    else this.opening = setTimeout(() => void this.open(), 200)
  }
  get state() {
    return this.store.getState()
  }
  private set(change: Partial<NotebookState>) {
    if (!this.gone) this.store.setState(change)
  }

  history() {
    return { past: this.past, future: this.future, places: [...this.state.places] }
  }
  restoreHistory({ past, future, places }: ReturnType<Notebook['history']>) {
    this.past = past
    this.future = future
    this.set({ undo: past.length, redo: future.length, places: new Map(places) })
  }

  private loading?: ReturnType<typeof readNotes>
  private failures = 0
  private dirty = false
  private attempts = 0

  private async open() {
    if (this.loading) return this.loading.catch(() => undefined)
    clearTimeout(this.opening)
    const loading = this.loading = this.book.key.then(key => readNotes({
      key, id: this.bytes instanceof Uint8Array ? idOf(this.bytes) : this.book.id, file: this.file,
    }))
    try {
      const { of, notes, carried } = await loading
      if (this.gone) return
      this.of = of
      const waiting = takeNotes(this.file)
      const saved = waiting ? mergeNotes(notes, waiting) : notes
      // Undoing an early edit must not undo the notes that arrived from disk.
      if (this.dirty) {
        const known = new Set(this.state.notes.map(note => note.id))
        const earlier = saved.filter(note => !known.has(note.id))
        const addEarlier = (step: readonly Note[]) => mergeNotes(earlier, step)
        this.past = this.past.map(addEarlier)
        this.future = this.future.map(addEarlier)
      }
      this.set({ ready: true, saved: true, notes: mergeNotes(saved, this.state.notes) })
      if (carried || waiting || this.dirty) this.save()
      void this.settle().then(() => this.lookForOthers())
    } catch (error) {
      if (this.gone) return
      if (this.dirty) this.set({ saved: false })
      if (this.failures || !fileChanged(error)) readFailed(this.file)
      this.opening = setTimeout(() => void this.open(), retryAfter(this.failures++))
    } finally {
      this.loading = undefined
    }
  }

  /** Only the enclosing page can save after the frame loses access to the PDF. */
  release() {
    if (this.of || !this.dirty || !this.state.notes.length) return
    this.dirty = false
    return { notes: this.state.notes }
  }

  close() {
    if (this.gone) return
    clearTimeout(this.opening)
    clearTimeout(this.timer)
    if (this.of) void this.write()
    else if (this.dirty && this.state.notes.length) {
      finishNotes(this.file, this.state.notes, this.identify, this.loading)
    }
    this.gone = true
  }

  // Finding passages again.

  /** Where they were first, page by page as they are read, and once all are read by their words anywhere. */
  private async settle() {
    const { book } = this
    const open = () => this.state.notes.filter((note) => note.kind.kind === 'passage' && !this.state.places.has(note.id))
    if (!open().length) return
    const near = (all: readonly Note[]) => {
      const found = new Map<string, readonly Part[]>()
      for (const note of all) {
        if (note.kind.kind !== 'passage') continue
        const { page } = note.kind.anchor.position
        const pages = 2 + Math.ceil(note.kind.anchor.quote.exact.length / 1000)
        const leaves = Array.from({ length: pages + 1 }, (_, n) => book.leaf(page - 1 + n))
        if (leaves.some((leaf, n) => !leaf && page - 1 + n >= 1 && page - 1 + n <= book.state.pages)) continue
        const text = new DocText(leaves, page - 1)
        const at = text.locate(note.kind.anchor, 'position')
        if (at) found.set(note.id, this.parts(text, at))
      }
      if (found.size) this.set({ places: new Map([...this.state.places, ...found]) })
    }
    near(open())
    if (!open().length) return
    await book.readAll(() => {
      near(open())
      return !this.gone && open().length > 0
    })
    if (this.gone) return
    const rest = open()
    if (!rest.length) return
    const text = book.whole()
    for (const note of rest) {
      if (note.kind.kind !== 'passage') continue
      const at = text.locate(note.kind.anchor)
      if (at) this.set({ places: new Map(this.state.places).set(note.id, this.parts(text, at)) })
      else this.set({ lost: new Set(this.state.lost).add(note.id) })
      await new Promise((done) => setTimeout(done))
      if (this.gone) return
    }
  }
  private parts(text: DocText, located: Located): Part[] {
    return text.pagesOf(located).flatMap(({ page, from, to }) => {
      const span = glyphsIn(this.book.index[page - 1]!, from, to)
      return span ? [{ page, first: span[0], last: span[1] }] : []
    })
  }
  /** The lines of a passage on a page, in points. */
  linesOn(id: string, page: number): Box[] {
    const part = this.state.places.get(id)?.find((one) => one.page === page)
    const text = part && this.book.held(page)
    return text ? spanBoxes(text.glyphs, this.book.blocksOf(text), part.first, part.last) : []
  }
  /** Where it is now: a passage may have moved since it was marked. */
  placeOf(note: Note): { page: number; x: number; y: number } | undefined {
    const first = this.state.places.get(note.id)?.[0]
    if (!first) return pointOf(note)
    const line = this.linesOn(note.id, first.page)[0]
    const was = pointOf(note)
    return line ? { page: first.page, x: line[0], y: line[1] } : { page: first.page, x: was?.x ?? 0, y: was?.page === first.page ? was.y : 0 }
  }
  /** A card's corner on its page. */
  cornerOf(note: Note): { page: number; x: number; y: number } | undefined {
    if (!note.card || note.kind.kind === 'desk') return
    if (note.kind.kind !== 'passage') return pointOf(note)
    const at = this.placeOf(note)
    return at && !this.state.lost.has(note.id) ? { page: at.page, x: at.x + note.card.offset[0], y: at.y + note.card.offset[1] } : undefined
  }

  // Changing them. Each change is one step back, and is on the disk a second later.

  /** False when a file has as many as it can. `of`: changes in a row of one thing are one step. */
  private change(notes: readonly Note[], of?: string): boolean {
    const before = this.state.notes
    if (notes === before) return true
    if (notes.length > MOST_NOTES || notes.reduce((sum, note) => sum + pointsOf(note), 0) > MOST_POINTS) return false
    if (!of || of !== this.last) this.past = [...this.past.slice(1 - UNDONE), before]
    this.last = of
    this.future = []
    this.set({ notes, undo: this.past.length, redo: 0 })
    this.save()
    return true
  }
  update(id: string, change: Partial<Note> | ((note: Note) => Note), of?: string): boolean {
    return this.change(
      this.state.notes.map((note) => (note.id === id ? (noteOf({ ...(typeof change === 'function' ? change(note) : { ...note, ...change }), id, edited: Math.max(now(), note.edited) }) ?? note) : note)),
      of && `${of} ${id}`,
    )
  }
  add(note: Pick<Note, 'kind'> & Partial<Note>): Note | undefined {
    const made = noteOf({ id: crypto.randomUUID(), hue: this.state.hue, card: null, created: now(), edited: now(), ...note })
    return made && this.change([...this.state.notes, made]) ? made : undefined
  }
  remove(id: string) {
    const { selected, editing } = this.state
    this.set({ ...(selected === id && { selected: undefined }), ...(editing === id && { editing: undefined }) })
    this.change(this.state.notes.filter((note) => note.id !== id))
    if (editing === id) this.book.host.focus({ preventScroll: true })
  }
  recolour(id: string, hue: Hue) {
    this.set({ hue })
    this.update(id, { hue })
  }
  step(way: 'undo' | 'redo'): boolean {
    const [from, to] = way === 'undo' ? [this.past, this.future] : [this.future, this.past]
    const notes = from.pop()
    if (!notes) return false
    const before = this.state.notes
    to.push(before)
    this.last = undefined
    this.set({ notes, undo: this.past.length, redo: this.future.length, editing: undefined, selected: undefined })
    this.save()
    this.stepImports(way, before, notes)
    // One that comes back may not have been looked for yet.
    void this.settle()
    return true
  }

  private save() {
    this.dirty = true
    this.attempts = 0
    if (!this.of && this.failures) this.set({ saved: false })
    clearTimeout(this.timer)
    this.timer = setTimeout(() => void this.write(), SAVE_AFTER)
  }

  /** An explicit save can also retry a failed read, but cannot pass a pending one. */
  async write() {
    if (this.gone || !this.dirty) return
    clearTimeout(this.timer)
    if (!this.of) await this.open()
    if (!this.of || this.gone || !this.dirty) return
    clearTimeout(this.timer)
    this.dirty = false
    const notes = this.state.notes
    const result = await call('app.pdf.keepNotes', { ...this.of, notes }).catch(() => false)
    if (this.gone || this.state.notes !== notes) return
    this.dirty = result === false
    this.set({ saved: result !== false })
    if (result !== true && this.attempts < 3) {
      this.timer = setTimeout(() => {
        this.dirty = true
        void this.write()
      }, retryAfter(this.attempts++))
    }
  }

  // On the pages.

  /** Marks the selection. With `card`, it is a note with words, open to type in. */
  async mark(selection: Selection, { hue = this.state.hue, card = false } = {}): Promise<Note | undefined> {
    if (card) this.early = ''
    try {
      const made = await this.marked(selection, hue, card)
      if (made && this.early) this.type(made.id, (this.state.notes.find(({ id }) => id === made.id)?.card?.text ?? '') + this.early)
      return made
    } finally {
      if (card) this.early = undefined
    }
  }
  /** What is typed before its card is there: a page of it may still have to be read. */
  private early?: string
  typeEarly(letter: string): boolean {
    if (this.early === undefined) return false
    this.early += letter
    return true
  }
  private async marked(selection: Selection, hue: Hue, card: boolean): Promise<Note | undefined> {
    const { book } = this
    const found = await this.passageOf(...Book.ends(selection))
    if (!found) return
    const { anchor, at, parts, text: words } = found
    // The same passage again takes the new colour: two on one would only be darker.
    const same = this.state.notes.find((note) => note.kind.kind === 'passage' && note.kind.anchor.position.page === anchor.position.page && note.kind.anchor.position.start === anchor.position.start && note.kind.anchor.quote.exact === anchor.quote.exact)
    this.set({ hue })
    book.clearSelection()
    if (same) {
      this.recolour(same.id, hue)
      if (card) this.edit(same.id)
      return same
    }
    const id = crypto.randomUUID()
    this.set({ places: new Map(this.state.places).set(id, parts) })
    const made = this.add({ id, hue, kind: { kind: 'passage', anchor, at, text: words } })
    if (made && card) this.edit(id)
    return made
  }
  /** The words from one letter to another, as they are kept, and where they are. */
  private async passageOf(from: Mark, to: Mark): Promise<(Passage & { parts: Part[] }) | undefined> {
    const { book } = this
    const words = await book.words({ a: from, b: { ...to, glyph: to.glyph + 1 } })
    if (!words) return
    for (let page = Math.max(from.page, 1); page <= Math.min(to.page + 2, book.state.pages); page++) if (!book.leaf(page)) await book.text(page)
    const last = await book.text(to.page + 1)
    const [start, end] = [book.index[from.page]!, book.index[to.page]!]
    // In reading order: from where the first letter starts to where the last ends (the two may be drawn the other way round).
    let [a, b] = from.page === to.page ? foldedRange(start, from.glyph, to.glyph) : [foldedStart(start, from.glyph), foldedRange(end, to.glyph, to.glyph)[1]]
    if (to.glyph >= last.glyphs.length) b = end.folded.length
    while (start.folded[a] === ' ') a++
    while (b > 0 && end.folded[b - 1] === ' ') b--
    const text = new DocText(Array.from({ length: to.page - from.page + 3 }, (_, n) => book.leaf(from.page + n)), from.page)
    const anchor = text.anchor([from.page + 1, a], [to.page + 1, b])
    const located = anchor && text.locate(anchor, 'position')
    const parts = located && this.parts(text, located)
    const page = parts?.[0] && (await book.text(parts[0].page))
    if (!anchor || !page || !parts?.[0]) return
    const lines = spanBoxes(page.glyphs, book.blocksOf(page), parts[0].first, parts[0].last)
    const first = lines[0]!
    return { anchor, at: { page: parts[0].page, x: first[0], y: first[1] }, text: words, parts }
  }
  private cardFor(note: Note): Card {
    const card = newCard()
    const part = this.state.places.get(note.id)?.[0]
    const page = part && this.book.held(part.page)
    const lines = part ? this.linesOn(note.id, part.page) : []
    if (!page || !lines.length) return card
    return { ...card, offset: cardPlace({ first: lines[0]!, bottom: lines.at(-1)![3], glyphs: page.glyphs, page: [page.width, page.height] }, card.size) }
  }
  /** Opens a note to type in. A highlight gets a card then. */
  edit(id: string) {
    if (this.state.editing && this.state.editing !== id) this.stopEditing()
    const note = this.state.notes.find((one) => one.id === id)
    if (!note || note.kind.kind === 'ink') return
    if (!note.card) this.update(id, { card: this.cardFor(note) }, 'words')
    this.set({ editing: id, selected: id, tool: undefined })
  }
  /** A card without words or ink is none: a passage is a highlight again, and any other note is gone. */
  stopEditing() {
    const { editing, notes } = this.state
    this.set({ editing: undefined })
    const note = notes.find((one) => one.id === editing)
    if (!note?.card || note.card.text.trim() || note.card.ink.strokes.length) return
    if (note.kind.kind === 'passage') this.update(note.id, { card: null, lifted: undefined }, 'words')
    else this.change(notes.filter((one) => one !== note), `words ${note.id}`)
  }
  type(id: string, text: string) {
    this.update(id, (note) => ({ ...note, card: { ...(note.card ?? this.cardFor(note)), text } }), 'words')
  }
  /** A card to type in, its corner where the page was pressed. */
  stick(page: number, [x, y]: Pair) {
    this.set({ tool: undefined })
    const made = this.add({ kind: { kind: 'spot', at: { page, x, y } } })
    if (made) this.edit(made.id)
    // Left empty, it is gone without a trace.
    this.last = made && `words ${made.id}`
  }
  /** One that is on no page. */
  loose() {
    const made = this.add({ kind: { kind: 'desk', at: { x: 0, y: 0 } } })
    if (made) this.edit(made.id)
    this.last = made && `words ${made.id}`
  }
  move(id: string, [x, y]: Pair) {
    this.update(id, (note) => {
      if (note.kind.kind === 'spot') return { ...note, kind: { ...note.kind, at: { ...note.kind.at, x, y } } }
      const at = this.placeOf(note)
      return note.card && at ? { ...note, card: { ...note.card, offset: [x - at.x, y - at.y] } } : note
    })
  }
  resize(id: string, size: Pair) {
    this.update(id, (note) => (note.card ? { ...note, card: { ...note.card, size } } : note))
  }
  /** Off its page and back exactly: its place on the page stays while it is off. */
  lift(id: string) {
    this.update(id, (note) => (note.lifted ? { ...note, lifted: undefined } : { ...note, lifted: { x: 0, y: 0 } }))
  }

  // The pen and the eraser.

  private inkAt(page: number, [x, y]: Pair): Target {
    const card = this.state.notes.findLast((note) => {
      const at = !note.lifted && this.cornerOf(note)
      return at && at.page === page && x >= at.x && y >= at.y && x <= at.x + note.card!.size[0] && y <= at.y + note.card!.size[1]
    })
    const at = card && this.cornerOf(card)
    return at ? { page, card: card.id, corner: [at.x, at.y] } : { page, corner: [0, 0] }
  }
  private inkOf(target: Target): Note | undefined {
    return this.state.notes.find((note) => (target.card ? note.id === target.card : note.kind.kind === 'ink' && note.kind.page === target.page))
  }
  /** Starts a stroke, or rubbing out. What it answers takes where the pointer goes, in points of the page, and its end. */
  press(page: number, from: Pair, scale: number): { to(point: Pair, at: number): void; end(point: Pair): void; cancel(): void } | undefined {
    const { tool } = this.state
    if (tool !== 'pen' && tool !== 'eraser') return
    const target = this.inkAt(page, from)
    const own = ([x, y]: Pair): Pair => [x - target.corner[0], y - target.corner[1]]
    if (tool === 'eraser') {
      const before = this.state.notes
      const drag = `rub ${++this.rubs}`
      let last = own(from)
      const to = (point: Pair) => {
        this.rub(target, last, own(point), REACH / scale, drag)
        last = own(point)
      }
      to(from)
      return { to, end: to, cancel: () => this.state.notes !== before && this.step('undo') }
    }
    const note = this.inkOf(target)
    const width = (note?.kind.kind === 'ink' ? note.kind.ink : note?.card?.ink)?.width ?? PEN_WIDTH
    const stroke = new Stroke()
    const show = () => this.set({ stroke: { ...target, width, points: stroke.points } })
    stroke.to(own(from), performance.now() / 1000, 0)
    show()
    return {
      to: (point, at) => {
        stroke.to(own(point), at, LEAST_STEP / scale)
        show()
      },
      end: (point) => {
        this.set({ stroke: undefined })
        this.draw(target, stroke.end(own(point)))
      },
      cancel: () => this.set({ stroke: undefined }),
    }
  }
  private rubs = 0
  /** All that is drawn on a page is one note. */
  private draw(target: Target, points: readonly Pair[]) {
    const note = this.inkOf(target)
    if (!note) this.add({ kind: { kind: 'ink', page: target.page, ink: { width: PEN_WIDTH, strokes: [points] } } })
    else this.update(note.id, (one) => withStrokes(one, (strokes) => [...strokes, points]))
  }
  /** Whole strokes go. A page with none left has no note. */
  private rub(target: Target, from: Pair, to: Pair, reach: number, drag: string) {
    const note = this.inkOf(target)
    const ink = note?.kind.kind === 'ink' ? note.kind.ink : note?.card?.ink
    if (!note || !ink) return
    const left = ink.strokes.filter((stroke) => !touches(stroke, from, to, reach + ink.width / 2))
    if (left.length === ink.strokes.length) return
    const gone = note.kind.kind === 'ink' && !left.length
    this.change(
      this.state.notes.flatMap((one) => (one !== note ? [one] : gone ? [] : [withStrokes(note, () => left)])),
      drag,
    )
  }

  // What other apps marked in the file.

  /** Those that are no notes yet are offered once. The ones that are notes are no longer drawn as they are in the file. */
  private async lookForOthers() {
    if (!this.of || this.gone) return
    const { key } = this.of
    const cached = await cachedMarks(key)
    if (cached?.length) await this.book.opened
    if (this.gone) return
    const seen = new Set<string>()
    for await (const marks of cached ? [cached] : this.book.marks()) {
      if (this.gone || !this.of) return
      if (!marks.length) continue
      if (!seen.size) {
        const { imported, notNow } = await call('app.pdf.imports', { key: this.of.key }).catch(() => ({ imported: [] as string[], notNow: false }))
        if (this.gone) return
        this.imported = new Set(imported)
        this.notNow = notNow
      }
      const fresh: OtherMark[] = []
      for (const mark of marks) {
        if (seen.has(mark.id)) continue
        seen.add(mark.id)
        this.others.push(mark)
        if (!this.imported.has(mark.id) && !this.isNote(mark)) fresh.push(mark)
      }
      this.hideOthers()
      if (!this.notNow && fresh.length) this.set({ offered: [...(this.state.offered ?? []), ...fresh] })
    }
    if (!cached && !this.gone && !this.book.locked) void saveMarks(key, this.others)
  }
  private notNow = false
  private imported = new Set<string>()
  private others: OtherMark[] = []
  private isNote = (mark: OtherMark) => this.state.notes.some((note) => note.id === mark.id || sameNote(note, mark))
  private hideOthers() {
    this.book.hide(this.others.filter((mark) => this.imported.has(mark.id) || this.isNote(mark)).map(({ ref }) => ref))
  }
  private keepImports(notNow: boolean) {
    this.notNow = notNow
    if (this.of) void call('app.pdf.keepImports', { key: this.of.key, imported: [...this.imported], notNow }).catch(() => {})
  }
  /** An import that is taken back is offered again, now or the next time. */
  private stepImports(way: 'undo' | 'redo', before: readonly Note[], after: readonly Note[]) {
    const has = (notes: readonly Note[], id: string) => notes.some((note) => note.id === id)
    const back = this.others.filter(({ id }) => way === 'undo' && has(before, id) && !has(after, id))
    const again = this.others.filter(({ id }) => !has(before, id) && has(after, id))
    if (!back.length && !again.length) return
    for (const { id } of back) this.imported.delete(id)
    for (const { id } of again) this.imported.add(id)
    const offered = [...(this.state.offered ?? []).filter((mark) => !this.imported.has(mark.id)), ...back]
    this.set({ offered: offered.length ? offered : undefined })
    this.hideOthers()
    this.keepImports(false)
  }
  putOffImport() {
    this.set({ offered: undefined })
    this.keepImports(true)
  }
  /** All in one step. Answers how many had nothing to hold on to, such as a highlight on a scan. */
  async importMarks(): Promise<number> {
    const { offered = [] } = this.state
    this.set({ offered: undefined })
    const made: Note[] = []
    const places = new Map<string, readonly Part[]>()
    for (const mark of offered) {
      const about = { id: mark.id, hue: mark.hue, created: mark.created ?? now(), edited: mark.edited ?? now() }
      const words = { ...newCard(), text: mark.words }
      if (mark.kind === 'ink') made.push({ ...about, kind: { kind: 'ink', page: mark.page, ink: { width: mark.width, strokes: mark.strokes } }, card: null })
      else if (mark.kind === 'card') {
        const size: Pair = mark.icon ? [...CARD_SIZE] : [Math.max(mark.box[2] - mark.box[0], 48), Math.max(mark.box[3] - mark.box[1], 32)]
        // Other apps put a comment's icon in the margin, where its card would hang over the side.
        const page = mark.icon ? await this.book.text(mark.page).catch(() => undefined) : undefined
        const x = page ? Math.max(Math.min(mark.box[0], page.width - size[0]), 0) : mark.box[0]
        made.push({ ...about, kind: { kind: 'spot', at: { page: mark.page, x, y: mark.box[1] } }, card: { ...words, size } })
      } else {
        const page = await this.book.text(mark.page).catch(() => undefined)
        const span = page && glyphsUnder(page.glyphs, mark.boxes)
        const found = span && (await this.passageOf({ page: mark.page - 1, glyph: span[0] }, { page: mark.page - 1, glyph: span[1] }))
        if (!found) continue
        const { parts, ...passage } = found
        places.set(mark.id, parts)
        const lines = spanBoxes(page.glyphs, this.book.blocksOf(page), ...span)
        made.push({ ...about, kind: { kind: 'passage', ...passage }, card: mark.words ? { ...words, offset: [0, lines.at(-1)![3] - lines[0]![1] + 6] } : null })
      }
    }
    const kept = made.flatMap((note) => noteOf(note) ?? [])
    // Another batch can finish while a highlight waits for its text.
    if (places.size) this.set({ places: new Map([...this.state.places, ...places]) })
    this.imported = new Set([...this.imported, ...kept.map(({ id }) => id)])
    this.change(bounded([...this.state.notes, ...kept]))
    this.hideOthers()
    this.keepImports(this.notNow)
    return offered.length - kept.length
  }

  /** What goes into a copy of the file. Notes that are on no page cannot, and `left` counts them. */
  async written(): Promise<{ marks: Written[]; left: number }> {
    const marks: Written[] = []
    let left = 0
    for (const note of this.state.notes) {
      const { hue, kind, card } = note
      if (kind.kind === 'ink') {
        marks.push({ kind: 'ink', page: kind.page, hue, ...kind.ink })
        continue
      }
      const parts = this.state.places.get(note.id) ?? []
      for (const [n, { page }] of parts.entries()) {
        await this.book.text(page)
        marks.push({ kind: 'highlight', page, hue, boxes: this.linesOn(note.id, page), ...(!n && card?.text.trim() && { words: card.text.trim() }) })
      }
      const corner = card && this.cornerOf(note)
      // A highlight has its words itself. What was drawn on its card needs the picture.
      if (corner && (!parts.length || card.ink.strokes.length)) marks.push({ kind: 'card', page: corner.page, hue, at: [corner.x, corner.y], card })
      else if (!parts.length) left++
    }
    return { marks, left }
  }

  select(id?: string) {
    if (this.state.editing && this.state.editing !== id) this.stopEditing()
    this.set({ selected: id })
  }
  take(tool?: Tool) {
    if (this.state.editing) this.stopEditing()
    this.set({ tool: this.state.tool === tool ? undefined : tool, selected: undefined })
  }

  /** The highlight or the underlined passage at a point of a page. The one marked last is on top. */
  passageAt(page: number, x: number, y: number): string | undefined {
    return this.state.notes.findLast(({ id, kind }) => kind.kind === 'passage' && this.linesOn(id, page).some(([l, t, r, b]) => x >= l && x <= r && y >= t && y <= b))?.id
  }
  /** The next or the one before, in page order, round at the ends. */
  go(by: 1 | -1) {
    const all = inPageOrder(this.state.notes).filter((note) => this.placeOf(note))
    if (!all.length) return
    const { spot, frames } = this.book.state
    const height = (page: number) => this.book.held(page)?.height ?? frames[0]!.height / frames[0]!.scale
    const from = all.findIndex(({ id }) => id === this.state.selected)
    const here = (note: Note) => {
      const at = this.placeOf(note)!
      return at.page > spot.page || (at.page === spot.page && at.y / height(at.page) > spot.down + 0.06)
    }
    const next = from >= 0 ? from + by : by > 0 ? all.findIndex(here) : all.findLastIndex((note) => !here(note))
    this.goTo(all[(next < 0 && by > 0 && from < 0 ? 0 : next + all.length) % all.length]!)
  }
  goTo(note: Note) {
    const at = this.placeOf(note)
    this.select(note.id)
    if (!at) return
    void this.book.text(at.page).then(({ height }) => {
      const now = this.placeOf(note) ?? at
      this.book.jump({ page: now.page, down: Math.max(now.y / height - 0.05, 0) })
    }, () => {})
  }
}
