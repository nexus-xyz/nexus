import { mkdir, mkdtemp, readdir, readFile, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it } from 'vitest'
import { pdfFiles } from './pdfFiles'

const reading = { spot: { page: 70, down: 0.25 }, zoom: { scale: 1.5 }, mode: 'book', contents: { open: true, width: 300 }, theme: 'dark' }
async function start(saving = true) {
  const root = await mkdtemp(join(tmpdir(), 'nexus-pdf-'))
  const [own, todays] = [join(root, 'own'), join(root, 'todays')]
  await mkdir(todays)
  return { own, todays, open: () => pdfFiles(own, todays, saving) }
}

it('keeps where a file was read, for the next start', async () => {
  const { own, open } = await start()
  await open().keepReading('/b/book.pdf', reading)
  expect(await open().reading('/b/book.pdf')).toEqual(reading)
  expect(await open().reading('/b/other.pdf')).toBeNull()
  expect(JSON.parse(await readFile(join(own, 'pdf-reading.json'), 'utf8'))).toEqual({ '/b/book.pdf': { reading, at: expect.any(Number) } })
})

it("opens a file where today's app left it, and does not write there", async () => {
  const { todays, open } = await start()
  const theirs = JSON.stringify({ '/b/book.pdf': { reading, at: 1 } })
  await writeFile(join(todays, 'pdf-reading.json'), theirs)
  const files = open()
  expect(await files.reading('/b/book.pdf')).toEqual(reading)
  await files.keepReading('/b/book.pdf', { ...reading, theme: 'sepia' })
  expect(await files.reading('/b/book.pdf')).toMatchObject({ theme: 'sepia' })
  expect(await readFile(join(todays, 'pdf-reading.json'), 'utf8')).toBe(theirs)
})

it('keeps the 500 files read last', async () => {
  const { own, open } = await start()
  await mkdir(own)
  await writeFile(join(own, 'pdf-reading.json'), JSON.stringify(Object.fromEntries(Array.from({ length: 500 }, (_, n) => [`/${n}.pdf`, { reading, at: n + 1 }]))))
  const files = open()
  await files.keepReading('/new.pdf', reading)
  expect([await files.reading('/0.pdf'), await files.reading('/1.pdf'), await files.reading('/new.pdf')]).toEqual([null, reading, reading])
})

it('writes nothing where an administrator turned saving off, and takes nothing that is no path or no reading', async () => {
  const { own, open } = await start(false)
  const files = open()
  await files.keepReading('/b/book.pdf', reading)
  expect(await files.reading('/b/book.pdf')).toEqual(reading)
  await expect(readFile(join(own, 'pdf-reading.json'))).rejects.toThrow()
  for (const [file, what] of [[7, reading], ['', reading], ['/a.pdf', 'x'], ['/a.pdf', { long: 'x'.repeat(3000) }]] as const) await files.keepReading(file, what)
  expect(await files.reading('/a.pdf')).toBeNull()
  expect(await files.reading('__proto__')).toBeNull()
})

// Notes. The form is that of today's app: what is written here is what its own files hold (nexus pdf_notes.rs).
const key = `f-${'ab'.repeat(16)}`
const other = `10-${'cd'.repeat(16)}`
const card = { text: 'fixed σ', offset: [0, 0], size: [150, 96], ink: { width: 2, strokes: [[[4, 30], [20.25, 31.5]]] } }
const passage = { kind: 'passage', anchor: { quote: { exact: 'the loss', prefix: 'before ', suffix: ' after' }, position: { page: 62, start: 40 } }, at: { page: 62, x: 72, y: 300.5 }, text: 'The loss' }
const kinds = [
  { id: 'a', hue: 'apricot', kind: { kind: 'spot', at: { page: 62, x: 300.296875, y: 120.703125 } }, card, created: 1, edited: 6, lifted: { x: 20, y: 40 } },
  { id: 'b', hue: 'iris', kind: passage, card: null, created: 2, edited: 7 },
  { id: 'c', hue: 'mint', kind: passage, card: { ...card, offset: [410, -12.5] }, created: 3, edited: 8 },
  { id: 'd', hue: 'ice', kind: { kind: 'desk', at: { x: 10, y: 20 } }, card, created: 4, edited: 9 },
  { id: 'e', hue: 'orchid', kind: { kind: 'ink', page: 3, ink: { width: 1.5, strokes: [[[1, 2], [3, 4]]] } }, card: null, created: 5, edited: 10 },
]
const book = { key, file: '/b/book.pdf' }
const fileOf = (folder: string, name = key) => join(folder, 'pdf-notes', `${name}.json`)

it('keeps every kind of note, as today’s app writes it', async () => {
  const { own, open } = await start()
  expect(await open().keepNotes(book, kinds)).toBe(true)
  expect(await open().notes(book)).toEqual({ notes: kinds, carried: false })
  expect(JSON.parse(await readFile(fileOf(own), 'utf8'))).toEqual({ version: 1, key, notes: kinds })
  // Its bytes name it: moved and renamed it has them still.
  expect((await open().notes({ key, file: '/moved.pdf' })).notes).toHaveLength(5)
  await open().keepNotes(book, [])
  await expect(readFile(fileOf(own))).rejects.toThrow()
})
it('carries the notes of a file that changed, by its path or by its own name for itself', async () => {
  const { open } = await start()
  const id = '0123456789abcdef0123'
  await open().keepNotes({ ...book, id }, kinds)
  expect(await open().notes({ key: other, file: book.file })).toEqual({ notes: kinds, carried: true })
  expect(await open().notes({ key: other, id, file: '/elsewhere.pdf' })).toMatchObject({ carried: true })
  expect(await open().notes({ key: other, file: '/elsewhere.pdf' })).toEqual({ notes: [], carried: false })
})
it('opens the notes of today’s app, leaves its files as they are, and does not bring back what was deleted', async () => {
  const { todays, open } = await start()
  await mkdir(join(todays, 'pdf-notes'))
  const theirs = JSON.stringify({ version: 1, key, notes: kinds })
  await writeFile(fileOf(todays), theirs)
  await writeFile(join(todays, 'pdf-notes', 'paths.json'), JSON.stringify({ [book.file]: { key, at: 1 } }))
  expect(await open().notes(book)).toEqual({ notes: kinds, carried: false })
  expect(await open().notes({ key: other, file: book.file })).toMatchObject({ carried: true })
  await open().keepNotes(book, [])
  expect((await open().notes(book)).notes).toEqual([])
  expect(await readFile(fileOf(todays), 'utf8')).toBe(theirs)
})
it('leaves out a damaged note and not the rest, and keeps the damaged file aside', async () => {
  const { own, open } = await start()
  await open().keepNotes(book, kinds)
  await writeFile(fileOf(own), JSON.stringify({ version: 1, key, notes: [{ ...kinds[0], kind: { kind: 'sideways' } }, ...kinds.slice(1)] }))
  expect((await open().notes(book)).notes).toEqual(kinds.slice(1))
  await writeFile(fileOf(own), '{ cut sho')
  expect((await open().notes({ ...book, file: '/x.pdf' })).notes).toEqual([])
  const names = await readdir(join(own, 'pdf-notes'))
  expect(names.filter((name) => name.includes('.aside-'))).toHaveLength(2)
})
it('does not touch notes of a later version, and takes no name that leads elsewhere', async () => {
  const { own, open } = await start()
  await mkdir(join(own, 'pdf-notes'), { recursive: true })
  await writeFile(fileOf(own), JSON.stringify({ version: 2, notes: [] }))
  await open().notes(book)
  expect((await readdir(join(own, 'pdf-notes')))[0]).toContain('.aside-')
  expect(await open().keepNotes({ key: '../../x', file: '/a.pdf' }, kinds)).toBe(false)
})
it('has them only while the app is open where nothing may be saved', async () => {
  const { own, open } = await start(false)
  const files = open()
  expect(await files.keepNotes(book, kinds)).toBe(false)
  expect((await files.notes(book)).notes).toEqual(kinds)
  await expect(readdir(join(own, 'pdf-notes'))).rejects.toThrow()
})

it("keeps which marks were imported as today's app does, and reads what it kept", async () => {
  const { own, todays, open } = await start()
  await mkdir(join(todays, 'pdf-imports'))
  await writeFile(join(todays, 'pdf-imports', `${key}.json`), JSON.stringify({ not_now: true, imported: ['a', 7] }))
  expect(await open().imports(key)).toEqual({ notNow: true, imported: ['a'] })
  await open().keepImports(key, { imported: ['b', 'a'], notNow: false })
  expect(JSON.parse(await readFile(join(own, 'pdf-imports', `${key}.json`), 'utf8'))).toEqual({ not_now: false, imported: ['a', 'b'] })
  expect(await open().imports(key)).toEqual({ notNow: false, imported: ['a', 'b'] })
  expect(await open().imports('../../x')).toEqual({ notNow: false, imported: [] })
})
