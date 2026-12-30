import { afterEach, expect, it, vi } from 'vitest'
import { createStore } from 'zustand'
import type { Book, BookState } from '../book'
import { Notebook } from '../notebook'
import { FRESH } from '../reading'
import { remember, restore } from './visit'
import { fromReader } from './protocol'

const disk = vi.hoisted(() => ({ notes: [] as unknown[] }))
vi.mock('../book', () => ({ Book: {} }))
vi.mock('@/services/platform', () => ({
  call: async (method: string, params: { notes: unknown[] }) => {
    if (method === 'app.pdf.notes') return { notes: disk.notes, carried: false }
    if (method === 'app.pdf.keepNotes') { disk.notes = params.notes; return true }
    if (method === 'app.pdf.imports') return { imported: [], notNow: false }
    return null
  },
}))
afterEach(() => { vi.useRealTimers(); disk.notes = [] })

function open() {
  const store = createStore<BookState>(() => ({
    labels: ['i', 'ii'], outline: [{ title: 'Orbit', open: true, depth: 0, end: 1 }],
    pages: 64, page: 5, spot: { page: 5, down: 0.125 }, layout: 'book', zoom: { scale: 1.75 }, theme: 'sepia',
    trail: { back: [{ page: 2, down: 0 }], forward: [{ page: 9, down: 0.2 }] }, typed: 'orbit',
  } as unknown as BookState))
  const book = {
    visibleScans: () => [[5, [{ text: 'orbit', box: [0, 0, 1, 1], confidence: 1, words: [] }]]],
    restoreScans: vi.fn(),
    visibleTexts: () => [[5, { glyphs: [{ text: 'o', box: [0, 0, 1, 1], em: 10 }], runs: [{ first: 0, offsets: [0] }], width: 612, height: 792 }]],
    restoreTexts: vi.fn(),
    host: { clientWidth: 500, scrollTop: 510.5, scrollLeft: 37 }, key: Promise.resolve('test'), store, get state() { return store.getState() },
    async *marks() { yield [] }, hide() {}, opened: Promise.resolve(), clearSelection() {},
  } as unknown as Book
  return new Notebook(book, new Uint8Array(4), 'test.pdf')
}

it('accepts only one complete reading order for Find when the frame rests', () => {
  vi.useFakeTimers()
  const notebook = open()
  const visit = remember({ notebook, contents: FRESH.contents, tab: 'notes', overlay: false })
  const page = visit.texts[0]![1]
  const accepts = (forFind: unknown) => fromReader({
    kind: 'picture', label: 'PDF', visit: { ...visit, texts: [[5, { ...page, forFind }]] },
  }, { size: 4, width: 4 })
  expect(accepts(page)).toBe(true)
  expect(accepts({})).toBe(false)
  expect(accepts({ ...page, glyphs: [] })).toBe(false)
  expect(accepts({ ...page, forFind: page })).toBe(false)
  notebook.close()
})

it('resumes the page, free zoom, paper, layout, sidebar, jump history and closed search without a selection', () => {
  vi.useFakeTimers()
  const notebook = open()
  const contents = { open: true, width: 311 }
  const visit = structuredClone(remember({ notebook, contents, tab: 'notes', overlay: false }))
  expect(fromReader({ kind: 'picture', visit, label: 'PDF, page 5 of 64' }, { size: 4, width: 4 })).toBe(true)
  expect(visit).toMatchObject({ top: 510.5, left: 37, tab: 'notes', reading: { ...FRESH, contents, spot: { page: 5, down: 0.125 }, mode: 'book', zoom: { scale: 1.75 }, theme: 'sepia' } })
  const next = open()
  next.book.store.setState({ labels: undefined, outline: [], typed: '', trail: { back: [], forward: [] } })
  restore(next, visit)
  expect(next.book.state.labels).toEqual(['i', 'ii'])
  expect(next.book.state.outline[0]?.title).toBe('Orbit')
  expect(next.book.restoreScans).toHaveBeenCalledWith(notebook.book.visibleScans())
  expect(next.book.restoreTexts).toHaveBeenCalledWith(notebook.book.visibleTexts())
  expect(next.book.state.typed).toBe('orbit')
  expect(next.book.state.trail).toEqual(notebook.book.state.trail)
  expect(next.book.state.selection).toBeUndefined()
})

it('flushes a card typed 100 ms before rest and preserves undo and redo', async () => {
  vi.useFakeTimers()
  const notebook = open()
  await vi.advanceTimersByTimeAsync(300)
  const card = notebook.add({ kind: { kind: 'spot', at: { page: 1, x: 10, y: 10 } } })!
  notebook.type(card.id, 'first')
  await vi.advanceTimersByTimeAsync(100)
  await notebook.write()
  const visit = structuredClone(remember({ notebook, contents: FRESH.contents, overlay: false, tab: undefined }))
  const next = open()
  restore(next, visit)
  await vi.advanceTimersByTimeAsync(300)
  expect(next.state.notes[0]?.card?.text).toBe('first')
  expect(next.step('undo')).toBe(true)
  expect(next.state.notes[0]?.card?.text).toBe('')
  expect(next.step('redo')).toBe(true)
  expect(next.state.notes[0]?.card?.text).toBe('first')
})
