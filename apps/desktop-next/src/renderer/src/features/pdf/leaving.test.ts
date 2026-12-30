import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { saveAll } from '@/models/leaving'
import type { Book } from './book'
import { Notebook } from './notebook'

// What the app asks of a page before it goes: save every note that waits, then answer.

const disk = vi.hoisted(() => ({ read: vi.fn(), save: vi.fn(), waiting: [] as boolean[], desktop: true, written: [] as unknown[] }))
vi.mock('@/models/notices', () => ({ notify: () => {} }))
vi.mock('@/services/platform', () => ({
  platform: () => ({ has: { desktop: disk.desktop } }),
  call: async (method: string, params: { notes: unknown; waiting: boolean }) => {
    if (method === 'app.desktop.waiting') return void disk.waiting.push(params.waiting)
    if (method === 'app.pdf.notes') return (await disk.read()) ?? { notes: [], carried: false }
    if (method !== 'app.pdf.keepNotes') return null
    const answer = (await disk.save(params)) ?? true
    if (answer !== false) disk.written.push(params.notes)
    return answer
  },
}))
vi.mock('./book', () => ({ Book: {} }))

const bookOf = (key: Promise<string> = Promise.resolve('file')) =>
  ({ key, opened: Promise.resolve(), host: { focus: () => {} }, state: { pages: 1, spot: { page: 1, down: 0 }, frames: [] }, async *marks() {}, hide: () => {} }) as unknown as Book
const made: Notebook[] = []
let files = 0
async function open(book = bookOf()) {
  const notebook = new Notebook(book, new Uint8Array([37, 80, 68, 70]), `/${files}.pdf`)
  made.push(notebook)
  await vi.advanceTimersByTimeAsync(300)
  return notebook
}
function card(notebook: Notebook) {
  notebook.stick(1, [30, 40])
  notebook.type(notebook.state.editing!, 'Oak')
}
/** What `saveAll` answered, or nothing while it waits. */
function leave() {
  const state: { failed?: number } = {}
  void saveAll().then((failed) => (state.failed = failed))
  return state
}
const settle = () => vi.advanceTimersByTimeAsync(0)
const gate = <T>() => Promise.withResolvers<T>()

beforeEach(() => {
  vi.useFakeTimers()
  files++
  disk.read.mockReset()
  disk.save.mockReset()
  disk.written = []
  disk.desktop = true
})
afterEach(async () => {
  disk.read.mockReset()
  disk.save.mockReset()
  for (const one of made.splice(0)) one.close()
  await saveAll()
  vi.useRealTimers()
})

it('saves an edit that is younger than the wait before a save', async () => {
  const notebook = await open()
  card(notebook)
  const state = leave()
  await settle()
  expect(disk.written).toHaveLength(1)
  expect(state.failed).toBe(0)
})

it('answers only after a write that is under way', async () => {
  const write = gate<true>()
  disk.save.mockReturnValueOnce(write.promise)
  const notebook = await open()
  card(notebook)
  await vi.advanceTimersByTimeAsync(1100)
  const state = leave()
  await settle()
  expect(state.failed).toBeUndefined()
  write.resolve(true)
  await settle()
  expect(state.failed).toBe(0)
})

it('waits for the identity of the file', async () => {
  const key = gate<string>()
  const notebook = await open(bookOf(key.promise))
  card(notebook)
  const state = leave()
  await settle()
  expect(state.failed).toBeUndefined()
  key.resolve('file')
  await settle()
  expect(disk.written).toHaveLength(1)
  expect(state.failed).toBe(0)
})

it('waits for the first read of the notes', async () => {
  const read = gate<undefined>()
  disk.read.mockReturnValueOnce(read.promise)
  const notebook = await open()
  card(notebook)
  const state = leave()
  await settle()
  expect(state.failed).toBeUndefined()
  read.resolve(undefined)
  await settle()
  expect(disk.written).toHaveLength(1)
  expect(state.failed).toBe(0)
})

it('saves the draft of a tab that was closed', async () => {
  const key = gate<string>()
  const notebook = await open(bookOf(key.promise))
  card(notebook)
  disk.read.mockRejectedValueOnce(new Error('Unavailable'))
  notebook.close()
  key.resolve('file')
  await settle()
  expect(disk.written).toHaveLength(0)
  const state = leave()
  await vi.advanceTimersByTimeAsync(100)
  expect(disk.written).toHaveLength(1)
  expect(state.failed).toBe(0)
})

it.each([
  [false, 1],
  ['notes-only', 0],
  [true, 0],
] as const)('counts a save that answers %s as %i files not saved', async (answer, failed) => {
  disk.save.mockReturnValue(answer)
  const notebook = await open()
  card(notebook)
  const state = leave()
  await settle()
  expect(state.failed).toBe(failed)
})

it('counts a save that fails', async () => {
  disk.save.mockRejectedValue(new Error('No reply'))
  const notebook = await open()
  card(notebook)
  const state = leave()
  await settle()
  expect(state.failed).toBe(1)
})

it('tries once more for a tab that was closed and whose save was refused, and counts it', async () => {
  disk.save.mockReturnValue(false)
  const notebook = await open()
  card(notebook)
  notebook.close()
  await settle()
  const state = leave()
  await settle()
  expect(disk.save).toHaveBeenCalledTimes(2)
  expect(state.failed).toBe(1)
})

it('does not count a tab that closes while the app saves, when its draft reaches the disk', async () => {
  const key = gate<string>()
  const notebook = await open(bookOf(key.promise))
  card(notebook)
  const state = leave()
  await settle()
  notebook.close()
  key.resolve('file')
  await settle()
  expect(disk.written).toHaveLength(1)
  expect(state.failed).toBe(0)
})

it('tries once more for a write under way that is then refused', async () => {
  const write = gate<boolean>()
  disk.save.mockReturnValueOnce(write.promise)
  const notebook = await open()
  card(notebook)
  await vi.advanceTimersByTimeAsync(1100)
  const state = leave()
  await settle()
  write.resolve(false)
  await settle()
  expect(disk.written).toHaveLength(1)
  expect(state.failed).toBe(0)
})

it('does not send the old list of a closed tab over a tab that has the file open again', async () => {
  disk.save.mockReturnValueOnce(false)
  const first = await open()
  card(first)
  first.close()
  await settle()
  await open()
  const state = leave()
  await settle()
  expect(disk.save).toHaveBeenCalledTimes(1)
  expect(state.failed).toBe(1)
})

it('says when a note starts to wait and when none waits any more', async () => {
  const notebook = await open()
  disk.waiting = []
  card(notebook)
  expect(disk.waiting).toEqual([true])
  await vi.advanceTimersByTimeAsync(1100)
  expect(disk.waiting).toEqual([true, false])
})

it('says nothing about a waiting note outside the installed app', async () => {
  disk.desktop = false
  const notebook = await open()
  disk.waiting = []
  card(notebook)
  await vi.advanceTimersByTimeAsync(1100)
  expect(disk.waiting).toEqual([])
})
