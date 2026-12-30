import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { newCard, type Note } from '@shared/pdfNotes'
import type { Book } from './book'
import { PdfSource } from './source'
import { keyOf } from './read/key'
import { Notebook } from './notebook'
import { DocText } from './read/anchor'
import { Blocks } from './read/blocks'
import type { Glyph } from './read/glyphs'
import { indexPage } from './read/pageIndex'
import type { OtherMark } from './read/marks'
import { typeset } from './read/sample'
import { NO_PAGE, textAcross } from './read/text'

// The rules are of nexus #2796 to #2901.

const disk = vi.hoisted(() => ({ read: vi.fn(), save: vi.fn(), warn: vi.fn(), marks: null as Uint8Array | null, kept: undefined as unknown, answer: { notes: [] as unknown[], carried: false }, imports: { imported: [] as string[], notNow: false } }))
vi.mock('@/models/notices', () => ({ notify: disk.warn }))
vi.mock('@/services/platform', () => ({
  call: async (method: string, params: { notes: unknown; bytes: Uint8Array }) => {
    if (method === 'app.pdf.cacheGet') return disk.marks
    if (method === 'app.pdf.cachePut') return void (disk.marks = params.bytes)
    if (method === 'app.pdf.notes') return disk.read() ?? disk.answer
    if (method === 'app.pdf.imports') return disk.imports
    if (method === 'app.pdf.keepImports') return void (disk.imports = params as never)
    disk.kept = params.notes
    return disk.save(params) ?? true
  },
}))
vi.mock('./book', () => ({ Book: { ends: ({ a, b }: { a: object; b: { page: number; glyph: number } }) => [a, { ...b, glyph: b.glyph - 1 }] } }))

let others: OtherMark[] = []
/** A file of pages, each of lines of type. */
function bookOf(...pages: string[][]): Book {
  const texts = pages.map((lines) => ({ glyphs: typeset(lines), width: 612, height: 792, runs: [] }))
  const index = texts.map(({ glyphs }) => indexPage(glyphs))
  const leaf = (page: number) => index[page - 1] && { text: index[page - 1]!.folded, lead: index[page - 1]!.lead }
  return {
    key: Promise.resolve('file'),
    opened: Promise.resolve(),
    index,
    leaf,
    host: { focus: () => {} },
    state: { pages: pages.length, spot: { page: 1, down: 0 }, frames: [] },
    held: (page: number) => texts[page - 1],
    blocksOf: (text: { glyphs: Glyph[] }) => Blocks.of(text.glyphs),
    text: async (page: number) => texts[page - 1],
    whole: () => new DocText(pages.map((_, n) => leaf(n + 1))),
    readAll: async (each?: () => void) => each?.(),
    clearSelection: () => {},
    jump: vi.fn(),
    async *marks() { yield others },
    hide: vi.fn(),
    words: ({ a, b }: { a: { page: number; glyph: number }; b: { page: number; glyph: number } }) => textAcross(a, { ...b, glyph: b.glyph - 1 }, (page) => texts[page] ?? NO_PAGE),
  } as unknown as Book
}
const LINES = ['the loss falls quickly', 'and then it falls slowly']
const some = (from: number, to: number, page = 0) => ({ a: { page, glyph: from }, b: { page, glyph: to } })
const made: Notebook[] = []
async function notebookOn(book: Book) {
  const notebook = new Notebook(book, new Uint8Array([37, 80, 68, 70]), '/a.pdf')
  made.push(notebook)
  await vi.advanceTimersByTimeAsync(300)
  return notebook
}
beforeEach(() => {
  vi.useFakeTimers()
  disk.read.mockReset()
  disk.save.mockReset()
  disk.warn.mockReset()
  disk.marks = null
  disk.kept = undefined
  disk.answer = { notes: [], carried: false }
  disk.imports = { imported: [], notNow: false }
  others = []
})
afterEach(() => {
  for (const one of made.splice(0)) one.close()
  vi.useRealTimers()
})

const earlier: Note = {
  id: 'earlier', created: 1, edited: 1, hue: 'mint',
  kind: { kind: 'spot', at: { page: 1, x: 10, y: 10 } },
  card: { ...newCard(), text: 'Earlier' },
}
function writeCard(notebook: Notebook) {
  notebook.stick(1, [30, 40])
  notebook.type(notebook.state.editing!, 'Oak')
  notebook.stopEditing()
}
it.each(['close', 'write'] as const)('retries unsaved words on %s after the automatic retries end', async action => {
  disk.save.mockReturnValue(false)
  const notebook = await notebookOn(bookOf(LINES))
  writeCard(notebook)
  await vi.advanceTimersByTimeAsync(120000)
  expect(disk.save).toHaveBeenCalledTimes(4)
  disk.save.mockReturnValue(true)
  await notebook[action]()
  expect(disk.save).toHaveBeenCalledTimes(5)
})

it('saves under the whole file key when the reader closes mid-block', async () => {
  const source = new PdfSource({
    bytes: Uint8Array.of(1, 2), width: 2, size: 4, sha256: '', cut: false, block: async () => Uint8Array.of(3, 4),
  })
  const book = bookOf(LINES)
  const key = Promise.withResolvers<string>()
  Object.defineProperty(book, 'key', { get: () => key.promise })
  const notebook = new Notebook(book, source, '/large.pdf')
  writeCard(notebook)
  await vi.advanceTimersByTimeAsync(300)
  notebook.close()
  source.close()
  key.reject(new Error('Reader closed'))
  await vi.advanceTimersByTimeAsync(3000)
  expect(disk.save).toHaveBeenCalledWith(expect.objectContaining({ key: await keyOf(Uint8Array.of(1, 2, 3, 4)) }))
})

it.each([true, false])('waits for a retry before warning about a rewritten file (recovered %s)', async recovered => {
  const book = bookOf(LINES)
  const changed = Object.assign(new Error(), { kind: 'changed' })
  const key = vi.fn().mockRejectedValueOnce(changed)
  if (recovered) key.mockResolvedValue('file')
  else key.mockRejectedValue(changed)
  Object.defineProperty(book, 'key', { get: key })
  const notebook = new Notebook(book, new Uint8Array(), '/rewritten-' + recovered)
  made.push(notebook)
  await vi.advanceTimersByTimeAsync(300)
  expect(disk.warn).not.toHaveBeenCalled()
  await vi.advanceTimersByTimeAsync(1100)
  expect(disk.warn).toHaveBeenCalledTimes(recovered ? 0 : 1)
  expect(notebook.state.ready).toBe(recovered)
})

it('shows the unsaved warning only when there is a local edit', async () => {
  disk.read.mockRejectedValueOnce(new Error('Unavailable'))
  const notebook = await notebookOn(bookOf(LINES))
  expect(notebook.state.saved).toBe(true)
  writeCard(notebook)
  expect(notebook.state.saved).toBe(false)
})

it('warns once across reopens until a good read', async () => {
  const reopen = async () => {
    const notebook = new Notebook(bookOf(LINES), new Uint8Array(), '/unavailable.pdf')
    await vi.advanceTimersByTimeAsync(300)
    notebook.close()
  }
  disk.read.mockRejectedValueOnce(new Error()).mockRejectedValueOnce(new Error())
  await reopen()
  await reopen()
  expect(disk.warn).toHaveBeenCalledTimes(1)
  await reopen()
  disk.read.mockRejectedValueOnce(new Error())
  await reopen()
  expect(disk.warn).toHaveBeenCalledTimes(2)
})

const both = [earlier, expect.objectContaining({ card: expect.objectContaining({ text: 'Oak' }) })]

it.each(['write', 'timer', 'close'])('keeps earlier notes when %s comes before the read ends', async action => {
  const read = Promise.withResolvers<typeof disk.answer>()
  disk.read.mockReturnValueOnce(read.promise)
  const notebook = await notebookOn(bookOf(LINES))
  writeCard(notebook)
  if (action === 'write') void notebook.write()
  if (action === 'close') notebook.close()
  await vi.advanceTimersByTimeAsync(1100)
  expect(disk.kept).toBeUndefined()
  read.resolve({ notes: [earlier], carried: false })
  await vi.advanceTimersByTimeAsync(1100)
  expect(disk.kept).toEqual(both)
})

it('keeps edits in memory through a failed read and retries before saving', async () => {
  disk.read.mockRejectedValueOnce(new Error('Unavailable')).mockRejectedValueOnce(new Error('Still unavailable'))
  disk.answer.notes = [earlier]
  const notebook = await notebookOn(bookOf(LINES))
  writeCard(notebook)
  await notebook.write()
  expect(disk.kept).toBeUndefined()
  expect(notebook.state).toMatchObject({ ready: false, saved: false, notes: [{ card: { text: 'Oak' } }] })
  await notebook.write()
  expect(disk.kept).toEqual(both)
  expect(notebook.state).toMatchObject({ ready: true, saved: true })
})

it('saves a card on close even before opening the notes file', async () => {
  disk.answer.notes = [earlier]
  const notebook = new Notebook(bookOf(LINES), new Uint8Array(), '/a.pdf')
  writeCard(notebook)
  notebook.close()
  await vi.advanceTimersByTimeAsync(1100)
  expect(disk.kept).toEqual(both)
})

it('keeps early edits when the file reopens before the first read finishes', async () => {
  const read = Promise.withResolvers<typeof disk.answer>()
  disk.read.mockReturnValueOnce(read.promise)
  const first = await notebookOn(bookOf(LINES))
  writeCard(first)
  first.close()
  disk.answer.notes = [earlier]
  const reopened = await notebookOn(bookOf(LINES))
  expect(reopened.state.notes).toEqual(both)
  reopened.type(reopened.state.notes[1]!.id, 'Oak tree')
  await reopened.write()
  read.resolve(disk.answer)
  await vi.advanceTimersByTimeAsync(2000)
  expect(disk.save).toHaveBeenCalledTimes(1)
  expect(disk.kept).toMatchObject([earlier, { card: { text: 'Oak tree' } }])
})

it('finishes a closed tab from its bytes after a failed read', async () => {
  const bytes = Uint8Array.of(1, 2, 3, 4)
  const notebook = new Notebook(bookOf(LINES), bytes, '/closed.pdf')
  disk.read.mockRejectedValueOnce(new Error('Unavailable'))
  disk.answer.notes = [earlier]
  writeCard(notebook)
  notebook.close()
  await vi.advanceTimersByTimeAsync(100)
  expect(disk.save).not.toHaveBeenCalled()
  await vi.advanceTimersByTimeAsync(3000)
  expect(disk.save).toHaveBeenCalledWith(expect.objectContaining({ key: await keyOf(bytes), notes: both }))
  expect(disk.warn).toHaveBeenCalledTimes(1)
})

it('keeps edits after close if the save request itself fails', async () => {
  disk.save.mockRejectedValue(new Error('Unavailable'))
  const first = new Notebook(bookOf(LINES), new Uint8Array(), '/offline.pdf')
  writeCard(first)
  first.close()
  await vi.advanceTimersByTimeAsync(120000)
  expect(disk.save).toHaveBeenCalledTimes(4)
  expect(disk.warn).toHaveBeenCalledOnce()
  expect(disk.warn).toHaveBeenCalledWith("These notes aren't saved. You lose them when Nexus closes.", { tone: 'error' })
  disk.save.mockReturnValue(true)
  disk.answer.notes = [earlier]
  const reopened = new Notebook(bookOf(LINES), new Uint8Array(), '/offline.pdf')
  made.push(reopened)
  await vi.advanceTimersByTimeAsync(300)
  expect(reopened.state.notes).toEqual(both)
  await reopened.write()
  expect(disk.kept).toEqual(both)
})

it('undoing an early card leaves the notes read from disk alone', async () => {
  disk.answer.notes = [earlier]
  const notebook = new Notebook(bookOf(LINES), new Uint8Array(), '/a.pdf')
  made.push(notebook)
  writeCard(notebook)
  await vi.advanceTimersByTimeAsync(300)
  expect(notebook.state.notes).toEqual(both)
  expect(notebook.step('undo')).toBe(true)
  expect(notebook.state.notes).toEqual([earlier])
})

it('retries a failed read by itself, warns once and saves the merged list', async () => {
  disk.answer.notes = [earlier]
  disk.read.mockRejectedValueOnce(new Error()).mockRejectedValueOnce(new Error())
  const notebook = await notebookOn(bookOf(LINES))
  writeCard(notebook)
  await vi.advanceTimersByTimeAsync(10000)
  expect(disk.kept).toEqual(both)
  expect(disk.warn).toHaveBeenCalledTimes(1)
  expect(notebook.state.saved).toBe(true)
})

it.each([false, 'notes-only'] as const)('bounds retries after a %s save and starts again on an edit', async result => {
  disk.save.mockReturnValue(result)
  const notebook = await notebookOn(bookOf(LINES))
  writeCard(notebook)
  await vi.advanceTimersByTimeAsync(120000)
  expect(disk.save).toHaveBeenCalledTimes(4)
  expect(notebook.state.saved).toBe(result === 'notes-only')
  disk.save.mockReturnValue(true)
  notebook.type(notebook.state.notes[0]!.id, 'Oak tree')
  await vi.advanceTimersByTimeAsync(120000)
  expect(disk.save).toHaveBeenCalledTimes(5)
  expect(notebook.state.saved).toBe(true)
})

it('merges matching cards once by the more recent edit when the read ends', async () => {
  const notebook = new Notebook(bookOf(LINES), new Uint8Array(), '/a.pdf')
  made.push(notebook)
  notebook.add(earlier)
  notebook.add({ ...earlier, id: 'second', edited: 5 })
  disk.answer.notes = [{ ...earlier, edited: 2 }, { ...earlier, id: 'second', edited: 4 }]
  await vi.advanceTimersByTimeAsync(2000)
  expect(notebook.state.notes.map(n => [n.id, n.edited])).toEqual([['earlier', 2], ['second', 5]])
})

it('marks a passage, keeps it a second later, and the same passage again takes the new colour', async () => {
  const notebook = await notebookOn(bookOf(LINES))
  await notebook.mark(some(4, 8), { hue: 'mint' })
  await notebook.mark(some(4, 8), { hue: 'ice' })
  expect(notebook.state.notes.map(({ hue, card, kind }) => [hue, card, kind.kind === 'passage' && kind.anchor.quote.exact])).toEqual([['ice', null, 'loss']])
  expect(disk.kept).toBeUndefined()
  await vi.advanceTimersByTimeAsync(1000)
  expect(disk.kept).toHaveLength(1)
})
it('takes what is typed before the card of a new note is there', async () => {
  const notebook = await notebookOn(bookOf(LINES))
  const making = notebook.mark(some(4, 8), { card: true })
  for (const letter of 'why?') expect(notebook.typeEarly(letter)).toBe(true)
  await making
  expect([notebook.state.notes[0]?.card?.text, notebook.typeEarly('n'), notebook.state.editing]).toEqual(['why?', false, notebook.state.notes[0]?.id])
  notebook.step('undo')
  expect(notebook.state.notes[0]?.card ?? null).toBeNull()
})
it('finds its passages in a file that changed, and says which are gone', async () => {
  const before = await notebookOn(bookOf(LINES))
  await before.mark(some(4, 14))
  await before.mark(some(26, 37))
  disk.answer = { notes: before.state.notes as Note[], carried: true }
  const now = await notebookOn(bookOf(['a new first page here'], ['the loss falls quickly', 'and that is all']))
  const [loss, slowly] = now.state.notes
  expect(now.state.places.get(loss!.id)?.[0]?.page).toBe(2)
  expect([...now.state.lost]).toEqual([slowly!.id])
  // It has its words still, and the changed file has its own notes from now on.
  await vi.advanceTimersByTimeAsync(1000)
  expect(disk.kept).toHaveLength(2)
})
it('goes back a step at a time: typing in a card is one', async () => {
  const notebook = await notebookOn(bookOf(LINES))
  await notebook.mark(some(4, 8), { card: true })
  const [{ id }] = notebook.state.notes as [Note]
  for (const text of ['w', 'wh', 'why']) notebook.type(id, text)
  notebook.stopEditing()
  notebook.recolour(id, 'iris')
  notebook.step('undo')
  expect(notebook.state.notes[0]).toMatchObject({ hue: 'apricot', card: { text: 'why' } })
  notebook.step('undo')
  expect(notebook.state.notes[0]?.card).toBeNull()
  notebook.step('undo')
  expect([notebook.state.notes, notebook.step('undo')]).toEqual([[], false])
  notebook.step('redo')
  expect(notebook.state.notes).toHaveLength(1)
})
it('a card left empty is gone, and a passage is a highlight again', async () => {
  const notebook = await notebookOn(bookOf(LINES))
  notebook.stick(1, [30, 40])
  expect(notebook.state.notes).toHaveLength(1)
  notebook.stopEditing()
  expect(notebook.state.notes).toEqual([])
  await notebook.mark(some(4, 8), { card: true })
  notebook.select()
  expect(notebook.state.notes[0]?.card).toBeNull()
})
it('unpins a note and pins it back exactly where it was', async () => {
  const notebook = await notebookOn(bookOf(LINES))
  notebook.stick(1, [30, 40])
  const [{ id }] = notebook.state.notes as [Note]
  notebook.type(id, 'here')
  notebook.stopEditing()
  notebook.move(id, [31.5, 60])
  const before = notebook.state.notes[0]
  notebook.lift(id)
  expect(notebook.state.notes[0]?.lifted).toBeDefined()
  notebook.lift(id)
  expect(notebook.state.notes[0]).toEqual(before)
})
it('finds the highlight under the pointer, the last one on top', async () => {
  const notebook = await notebookOn(bookOf(LINES))
  await notebook.mark(some(0, 14))
  await notebook.mark(some(4, 8))
  expect(notebook.passageAt(1, 75, 105)).toBe(notebook.state.notes[1]!.id)
  expect(notebook.passageAt(1, 55, 105)).toBe(notebook.state.notes[0]!.id)
  expect(notebook.passageAt(1, 55, 300)).toBeUndefined()
})
it('keeps what is drawn on a page as one note, and rubs out whole strokes in one step', async () => {
  const notebook = await notebookOn(bookOf(LINES))
  notebook.take('pen')
  for (const y of [10, 40, 200]) {
    const hand = notebook.press(1, [10, y], 1)!
    for (let n = 1; n < 20; n++) hand.to([10 + n * 5, y], 1 + n / 120)
    hand.end([110, y])
  }
  const strokes = () => notebook.state.notes.map(({ kind }) => (kind.kind === 'ink' ? kind.ink.strokes.length : 0))
  expect(strokes()).toEqual([3])
  notebook.take('eraser')
  const rub = notebook.press(1, [50, 0], 1)!
  rub.to([50, 20], 0)
  rub.end([50, 60])
  expect(strokes()).toEqual([1])
  notebook.step('undo')
  expect(strokes()).toEqual([3])
  notebook.press(1, [50, 0], 1)!.end([50, 300])
  expect(strokes()).toEqual([])
})
it('draws on the card that is under the pen', async () => {
  const notebook = await notebookOn(bookOf(LINES))
  notebook.stick(1, [30, 400])
  notebook.type(notebook.state.notes[0]!.id, 'here')
  notebook.take('pen')
  const hand = notebook.press(1, [40, 420], 1)!
  hand.end([60, 430])
  expect(notebook.state.notes).toHaveLength(1)
  expect(notebook.state.notes[0]?.card?.ink.strokes[0]?.at(-1)).toEqual([30, 30])
})

const { glyphs } = { glyphs: typeset(LINES) }
const mark = (id: string, more: object) => ({ id, ref: `${id}R`, page: 1, hue: 'mint', words: '', box: [0, 0, 60, 40], ...more }) as unknown as OtherMark
const others3 = () => [
  mark('h', { kind: 'highlight', words: 'why?', boxes: [[glyphs[4]!.box[0], glyphs[4]!.box[1], glyphs[7]!.box[2], glyphs[7]!.box[3]]] }),
  mark('t', { kind: 'card', icon: false, words: 'a box', box: [10, 300, 210, 310] }),
  mark('i', { kind: 'ink', width: 2, strokes: [[[1, 1], [9, 9]]] }),
  mark('scan', { kind: 'highlight', boxes: [[0, 700, 9, 709]] }),
]
it('imports what other apps marked in one step, and offers it once', async () => {
  others = others3()
  const notebook = await notebookOn(bookOf(LINES))
  expect(notebook.state.notes).toEqual([])
  expect(notebook.state.offered).toHaveLength(4)
  // One lay on no words.
  expect(await notebook.importMarks()).toBe(1)
  const [loss, box, ink] = notebook.state.notes
  expect([loss!.kind.kind === 'passage' && loss!.kind.text, loss!.card?.text, loss!.card?.offset[0]]).toEqual(['loss', 'why?', 0])
  expect(box).toMatchObject({ kind: { kind: 'spot', at: { page: 1, x: 10, y: 300 } }, card: { text: 'a box', size: [200, 32] } })
  expect(ink).toMatchObject({ kind: { kind: 'ink', page: 1 }, card: null })
  expect(notebook.book.hide).toHaveBeenLastCalledWith(['hR', 'tR', 'iR'])
  // Deleted, it does not come back.
  notebook.remove('t')
  expect((await notebookOn(bookOf(LINES))).state.offered?.map(({ id }) => id)).toEqual(['scan'])
})
it('keeps the card of a comment in the margin on its page', async () => {
  others = [mark('c', { kind: 'card', icon: true, words: 'here', box: [590, 200, 610, 220] })]
  const notebook = await notebookOn(bookOf(LINES))
  await notebook.importMarks()
  expect(notebook.state.notes[0]).toMatchObject({ kind: { at: { x: 612 - 150, y: 200 } }, card: { size: [150, 96] } })
})
it('offers an import again that was taken back, and none after Not now', async () => {
  others = others3().slice(0, 2)
  const notebook = await notebookOn(bookOf(LINES))
  await notebook.importMarks()
  notebook.step('undo')
  expect(notebook.state.notes).toEqual([])
  expect(notebook.book.hide).toHaveBeenLastCalledWith([])
  expect(notebook.state.offered).toHaveLength(2)
  notebook.step('redo')
  expect([notebook.state.notes.length, notebook.state.offered, disk.imports.imported]).toEqual([2, undefined, ['h', 't']])
  notebook.step('undo')
  notebook.putOffImport()
  expect((await notebookOn(bookOf(LINES))).state.offered).toBeUndefined()
})
it('puts what is on a page into a copy, and counts the rest', async () => {
  const notebook = await notebookOn(bookOf(LINES))
  await notebook.mark(some(4, 8), { card: true })
  notebook.type(notebook.state.notes[0]!.id, ' why? ')
  notebook.stick(1, [20, 300])
  notebook.type(notebook.state.notes[1]!.id, 'here')
  notebook.loose()
  notebook.type(notebook.state.notes[2]!.id, 'nowhere')
  const { marks, left } = await notebook.written()
  expect(marks.map((one) => [one.kind, 'words' in one ? one.words : one.kind === 'card' && one.card.text])).toEqual([['highlight', 'why?'], ['card', 'here']])
  expect(left).toBe(1)
})

it('adds distant marks once and keeps them available through undo and redo', async () => {
  const book = bookOf(LINES)
  const [near, far] = others3()
  book.marks = async function* () {
    yield [near!]
    await new Promise((done) => setTimeout(done, 500))
    yield [near!, far!]
  }
  const notebook = await notebookOn(book)
  expect(notebook.state.offered).toEqual([near])
  await notebook.importMarks()
  await vi.advanceTimersByTimeAsync(500)
  expect(notebook.state.offered).toEqual([far])
  notebook.step('undo')
  expect(notebook.state.offered).toEqual([far, near])
  notebook.step('redo')
  expect(notebook.state.offered).toEqual([far])
})

it('keeps a dismissed import bar closed when distant marks arrive', async () => {
  const book = bookOf(LINES)
  book.marks = async function* () {
    yield others3().slice(0, 1)
    await new Promise((done) => setTimeout(done, 500))
    yield others3().slice(1)
  }
  const notebook = await notebookOn(book)
  expect(notebook.state.offered).toHaveLength(1)
  notebook.putOffImport()
  await vi.advanceTimersByTimeAsync(500)
  expect(notebook.state.offered).toBeUndefined()
})

it('keeps both imports when a distant mark finishes before a nearby comment', async () => {
  const book = bookOf(LINES)
  book.marks = async function* () {
    yield [mark('near', { kind: 'card', icon: true, words: 'here' })]
    await new Promise((done) => setTimeout(done, 500))
    yield [mark('far', { kind: 'card', icon: false, words: 'there' })]
  }
  const notebook = await notebookOn(book)
  const text = book.text
  book.text = async (page) => {
    await new Promise((done) => setTimeout(done, 1000))
    return text(page)
  }
  const first = notebook.importMarks()
  await vi.advanceTimersByTimeAsync(500)
  await notebook.importMarks()
  await vi.advanceTimersByTimeAsync(500)
  await first
  expect(notebook.state.notes.map(({ id }) => id)).toEqual(['far', 'near'])
})

it('reuses a complete marks scan and checks current imports on reopen', async () => {
  others = others3()
  await notebookOn(bookOf(LINES))
  disk.imports.imported = ['t']
  const book = bookOf(LINES)
  const scan = vi.spyOn(book, 'marks')
  const notebook = await notebookOn(book)
  expect(scan).not.toHaveBeenCalled()
  expect(notebook.state.offered?.map(({ id }) => id)).toEqual(['h', 'i', 'scan'])
  expect(book.hide).toHaveBeenCalledWith(['tR'])
})

it('caches an empty scan but never saves a scan interrupted by close', async () => {
  const book = bookOf(LINES)
  book.marks = async function* () {
    yield others3()
    await new Promise((done) => setTimeout(done, 500))
  }
  const notebook = await notebookOn(book)
  notebook.close()
  await vi.advanceTimersByTimeAsync(500)
  expect(disk.marks).toBeNull()
  await notebookOn(bookOf(LINES))
  const reopened = bookOf(LINES)
  const scan = vi.spyOn(reopened, 'marks')
  await notebookOn(reopened)
  expect(scan).not.toHaveBeenCalled()
})

it('says the damaged file was kept and leaves the recovered notes available', async () => {
  disk.read.mockResolvedValueOnce({ notes: [earlier], carried: false, damaged: true })
  const first = await notebookOn(bookOf(LINES))
  expect(first.state.notes).toEqual([earlier])
  expect(disk.warn).toHaveBeenCalledExactlyOnceWith("Couldn't read all your notes. Nexus kept the damaged file.", { tone: 'error' })
  first.close()
  await notebookOn(bookOf(LINES))
  expect(disk.warn).toHaveBeenCalledOnce()
})
