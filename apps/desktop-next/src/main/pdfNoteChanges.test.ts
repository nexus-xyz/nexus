import { mkdir, mkdtemp, readdir, readFile, rename, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, expect, it, vi } from 'vitest'
import { type Note, MOST_NOTES, MOST_POINTS } from '../shared/pdfNotes'
import { pdfFiles } from './pdfFiles'

vi.mock(import('node:fs/promises'), async (original) => {
  const fs = await original()
  return { ...fs, rename: vi.fn(fs.rename) }
})
afterEach(() => { vi.mocked(rename).mockReset() })

// A save that names only what its writer changed: two writers of one file do not undo each other.
const key = `f-${'ab'.repeat(16)}`
const book = { key, file: '/b/book.pdf' }
const note = (id: string, edited = 5, hue: Note['hue'] = 'mint'): Note => ({ id, hue, kind: { kind: 'ink', page: 1, ink: { width: 2, strokes: [[[1, 2]]] } }, card: null, created: 1, edited })
let saves = 0
const save = (put: Note[] = [], remove: { id: string; edited: number }[] = []) => ({ save: `s${++saves}`, put, remove })
const gone = ({ id, edited }: Note) => ({ id, edited })

async function start(saving = true, kept: Note[] = []) {
  const root = await mkdtemp(join(tmpdir(), 'nexus-pdf-'))
  const [own, todays] = [join(root, 'own'), join(root, 'todays')]
  const file = join(own, 'pdf-notes', `${key}.json`)
  await mkdir(join(own, 'pdf-notes'), { recursive: true })
  await mkdir(join(todays, 'pdf-notes'), { recursive: true })
  if (kept.length) await writeFile(file, JSON.stringify({ version: 1, key, notes: kept }))
  const open = () => pdfFiles(own, todays, saving)
  const files = open()
  const ids = async (from = files) => (await from.notes(book)).notes.map(({ id }) => id)
  return { own, todays, file, files, open, ids }
}

it("does not bring back a note that a pane on a copy of the file deleted (P1)", async () => {
  const { files, open, ids } = await start(true, [note('ash')])
  expect(await files.keepNotes({ key, file: '/copy.pdf' }, save([], [gone(note('ash'))]))).toBe(true)
  expect(await files.keepNotes(book, save([note('birch')]))).toBe(true)
  expect(await ids(open())).toEqual(['birch'])
})

it('keeps what a writer never saw: saved while its own save was on the way, or after (P7, P8)', async () => {
  const { files, ids } = await start(true, [note('oak')])
  const page = files.keepNotes(book, save([note('birch')]))
  const reader = files.keepNotes(book, save([note('oak', 6, 'ice')]))
  expect(await Promise.all([page, reader])).toEqual([true, true])
  expect(await files.keepNotes(book, save([note('elm')]))).toBe(true)
  expect(await ids()).toEqual(['oak', 'birch', 'elm'])
})

it('keeps a note that was edited after the version its remover saw', async () => {
  const { files, ids } = await start(true, [note('ash', 9), note('oak', 9)])
  expect(await files.keepNotes(book, save([], [{ id: 'ash', edited: 8 }, { id: 'oak', edited: 9 }]))).toBe(true)
  expect(await ids()).toEqual(['ash'])
})

it('does not put an older version over a newer one, and the later save wins a tie', async () => {
  const { files } = await start(true, [note('ash', 9), note('oak', 9)])
  expect(await files.keepNotes(book, save([note('ash', 8, 'ice'), note('oak', 9, 'ice')]))).toBe(true)
  expect((await files.notes(book)).notes.map(({ hue }) => hue)).toEqual(['mint', 'ice'])
})

it('changes nothing when a save is sent again, also after another pane saved', async () => {
  const { files, ids } = await start(true, [note('oak')])
  const once = save([note('birch')], [gone(note('oak'))])
  expect(await files.keepNotes(book, once)).toBe(true)
  expect(await files.keepNotes(book, save([note('oak', 5)], [gone(note('birch'))]))).toBe(true)
  expect(await files.keepNotes(book, once)).toBe(true)
  expect(await ids()).toEqual(['oak'])
})

it('keeps the result of a change in memory where nothing may be written', async () => {
  const { files, file, ids } = await start(false, [note('ash'), note('oak')])
  const before = await readFile(file, 'utf8')
  expect(await files.keepNotes(book, save([note('birch')], [gone(note('ash'))]))).toBe(false)
  expect(await files.keepNotes(book, save([note('elm')]))).toBe(false)
  expect(await ids()).toEqual(['oak', 'birch', 'elm'])
  expect(await readFile(file, 'utf8')).toBe(before)
})

it('keeps the result after a failed write, and writes it with the next save', async () => {
  const { files, open, ids } = await start(true, [note('ash'), note('oak')])
  vi.mocked(rename).mockRejectedValueOnce(new Error('Disk full'))
  const once = save([note('birch')], [gone(note('ash'))])
  expect(await files.keepNotes(book, once)).toBe(false)
  expect(await ids()).toEqual(['oak', 'birch'])
  expect(await files.keepNotes(book, once)).toBe(true)
  expect(await ids(open())).toEqual(['oak', 'birch'])
})

it('applies what it holds to a damaged file once it can be moved aside, and never writes over it', async () => {
  const { own, file, files, open, ids } = await start()
  const damaged = JSON.stringify({ version: 1, key, notes: [note('ash'), note('oak'), null] })
  await writeFile(file, damaged)
  vi.mocked(rename).mockRejectedValueOnce(new Error('Backup failed'))
  expect(await files.keepNotes(book, save([note('birch')], [gone(note('ash'))]))).toBe(false)
  expect(await readFile(file, 'utf8')).toBe(damaged)
  expect(await ids()).toEqual(['oak', 'birch'])
  expect(await files.keepNotes(book, save([note('elm')]))).toBe(true)
  expect(await ids(open())).toEqual(['oak', 'birch', 'elm'])
  const aside = (await readdir(join(own, 'pdf-notes'))).find((name) => name.includes('aside'))!
  expect(await readFile(join(own, 'pdf-notes', aside), 'utf8')).toBe(damaged)
})

it.each(["today's app", 'the file as it was before'])('keeps the notes that come from %s with the first change', async (from) => {
  const { own, todays, files, open, ids } = await start()
  const old = `10-${'cd'.repeat(16)}`
  const [folder, name] = from === "today's app" ? [todays, key] : [own, old]
  await writeFile(join(folder, 'pdf-notes', `${name}.json`), JSON.stringify({ version: 1, key: name, notes: [note('ash'), note('oak')] }))
  if (name === old) await writeFile(join(own, 'pdf-notes', 'paths.json'), JSON.stringify({ [book.file]: { key: old, at: 1 } }))
  expect(await files.keepNotes(book, save([note('birch')], [gone(note('ash'))]))).toBe(true)
  expect(await ids(open())).toEqual(['oak', 'birch'])
})

it.each([
  ['no name', { put: [note('x')], remove: [] }],
  ['a name too long', { save: 'x'.repeat(65), put: [], remove: [] }],
  ['no list to remove', { save: 'a', put: [note('x')] }],
  ['a damaged note', { save: 'b', put: [note('x'), { id: 'y' }], remove: [] }],
  ['a damaged removal', { save: 'c', put: [note('x')], remove: [{ id: '', edited: 1 }] }],
  ['too many notes', { save: 'd', put: Array(MOST_NOTES + 1).fill(note('x')), remove: [] }],
  ['too many removals', { save: 'e', put: [], remove: Array(MOST_NOTES + 1).fill({ id: 'ash', edited: 9 }) }],
  ['more ink than a file keeps', { save: 'f', put: [{ ...note('x'), kind: { kind: 'ink', page: 1, ink: { width: 2, strokes: [Array(MOST_POINTS).fill([1, 1])] } } }], remove: [] }],
])('refuses a change with %s, whole', async (_, change) => {
  const { files, file } = await start(true, [note('ash')])
  const before = await readFile(file, 'utf8')
  // A refusal is no answer: the writer has the only copy still.
  await expect(files.keepNotes(book, change)).rejects.toThrow('refused')
  expect(await readFile(file, 'utf8')).toBe(before)
})

it('refuses a change that would leave more than a file keeps, rather than cut it', async () => {
  const { files, ids } = await start(true, Array.from({ length: MOST_NOTES }, (_, n) => note(`n${n}`)))
  await expect(files.keepNotes(book, save([note('one more')]))).rejects.toThrow('refused')
  expect(await files.keepNotes(book, save([note('one more')], [gone(note('n0'))]))).toBe(true)
  expect((await ids()).at(-1)).toBe('one more')
})
