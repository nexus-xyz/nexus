import { promises as fs } from 'node:fs'
import { mkdir, mkdtemp, readdir, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, expect, it, vi } from 'vitest'
import { pdfFiles } from './pdfFiles'

vi.mock(import('node:fs/promises'), async (original) => {
  const fs = await original()
  return { ...fs, rename: vi.fn(fs.rename) }
})

afterEach(() => { vi.mocked(rename).mockReset() })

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

it('reports an unreadable notes file under the current key and both earlier keys', async () => {
  const { own, open } = await start()
  const id = '0123456789abcdef'
  await mkdir(fileOf(own), { recursive: true })
  await writeFile(fileOf(own, 'paths'), JSON.stringify({ [book.file]: { key, id, at: 1 } }))
  for (const ofBook of [book, { key: other, file: book.file }, { key: other, file: '/moved.pdf', id }]) {
    await expect(open().notes(ofBook)).rejects.toMatchObject({ code: 'EISDIR' })
  }
})

it('can save when the older app cannot be read, without bringing deleted notes back', async () => {
  const { own, todays, open } = await start()
  await mkdir(fileOf(todays), { recursive: true })
  await writeFile(fileOf(todays, 'paths'), JSON.stringify({ [book.file]: { key, at: 1 } }))
  expect((await open().notes(book)).notes).toEqual([])
  expect((await open().notes({ ...book, key: other })).notes).toEqual([])
  expect(await open().keepNotes(book, kinds)).toBe(true)
  expect(await open().keepNotes(book, [])).toBe(true)
  await rm(fileOf(todays), { recursive: true })
  await writeFile(fileOf(todays), JSON.stringify({ version: 1, key, notes: kinds }))
  expect((await open().notes(book)).notes).toEqual([])
  expect(JSON.parse(await readFile(fileOf(own), 'utf8')).notes).toEqual([])
})

it.each(['{', JSON.stringify({ notes: [kinds[0], null] })])('refuses to replace damaged notes when the backup fails (%#)', async text => {
  const { own, open } = await start()
  await mkdir(join(own, 'pdf-notes'), { recursive: true })
  await writeFile(fileOf(own), text)
  vi.mocked(rename).mockRejectedValueOnce(new Error('Could not move notes'))
  await expect(open().notes(book)).rejects.toThrow()
  expect(await readFile(fileOf(own), 'utf8')).toBe(text)
})

it('reports an unreadable path list only in the writable folder', async () => {
  const { own, todays, open } = await start()
  await mkdir(fileOf(todays, 'paths'), { recursive: true })
  expect((await open().notes(book)).notes).toEqual([])
  await mkdir(fileOf(own, 'paths'), { recursive: true })
  await expect(open().notes(book)).rejects.toMatchObject({ code: 'EISDIR' })
  expect(await open().keepNotes(book, kinds)).toBe('notes-only')
  expect(await readdir(fileOf(own, 'paths'))).toEqual([])
  expect(JSON.parse(await readFile(fileOf(own), 'utf8')).notes).toEqual(kinds)
})

it('does not replace a damaged path list when it cannot be moved aside', async () => {
  const { own, open } = await start()
  await mkdir(join(own, 'pdf-notes'), { recursive: true })
  await writeFile(fileOf(own, 'paths'), '{')
  vi.mocked(rename).mockRejectedValueOnce(new Error('Could not move paths'))
  await expect(open().notes(book)).rejects.toThrow('Could not move paths')
  vi.mocked(rename).mockRejectedValueOnce(new Error('Could not move paths'))
  expect(await open().keepNotes(book, [])).toBe('notes-only')
  expect(await readFile(fileOf(own, 'paths'), 'utf8')).toBe('{')
})

it('can read and save notes after moving a damaged path list aside', async () => {
  const { own, open } = await start()
  const folder = join(own, 'pdf-notes')
  await mkdir(folder, { recursive: true })
  await writeFile(fileOf(own, 'paths'), '{')
  expect((await open().notes(book)).notes).toEqual([])
  expect(await open().keepNotes(book, kinds)).toBe(true)
  const backup = (await readdir(folder)).find(name => name.startsWith('paths.aside-'))
  expect(await readFile(join(folder, backup!), 'utf8')).toBe('{')
  expect((await open().notes(book)).notes).toEqual(kinds)
})

it('leaves a damaged path list alone when saving is off', async () => {
  const { own, open } = await start(false)
  await mkdir(join(own, 'pdf-notes'), { recursive: true })
  await writeFile(fileOf(own, 'paths'), '{')
  expect((await open().notes(book)).notes).toEqual([])
  expect(await readFile(fileOf(own, 'paths'), 'utf8')).toBe('{')
})

it('returns the readable notes when writing the repaired file fails', async () => {
  const { own, open } = await start()
  const folder = join(own, 'pdf-notes')
  await mkdir(folder, { recursive: true })
  const damaged = JSON.stringify({ notes: [kinds[0], null] })
  await writeFile(fileOf(own), damaged)
  vi.mocked(rename).mockImplementationOnce(fs.rename).mockRejectedValueOnce(new Error('Could not write notes'))
  const { notes } = await open().notes(book)
  expect(notes).toEqual([kinds[0]])
  const backup = (await readdir(folder)).find(name => name.startsWith(key + '.aside-'))
  expect(await readFile(join(folder, backup!), 'utf8')).toBe(damaged)
  expect(await open().keepNotes(book, notes)).toBe(true)
  expect((await open().notes(book)).notes).toEqual(notes)
})

it('repairs a missing list entry on open and finds those notes after the file changes', async () => {
  const { own, open } = await start()
  await mkdir(fileOf(own, 'paths'), { recursive: true })
  expect(await open().keepNotes(book, kinds)).toBe('notes-only')
  await rm(fileOf(own, 'paths'), { recursive: true })
  const restarted = open()
  expect((await restarted.notes(book)).notes).toEqual(kinds)
  expect(await restarted.notes({ ...book, key: other })).toEqual({ notes: kinds, carried: true })
})

it('keeps a failed write through close, and reads from disk again after saving', async () => {
  const { own, open } = await start()
  const files = open()
  await files.keepNotes(book, kinds.slice(1))
  vi.mocked(rename).mockRejectedValueOnce(new Error('Disk full'))
  expect(await files.keepNotes(book, kinds)).toBe(false)
  expect((await files.notes(book)).notes).toEqual(kinds)
  expect((await open().notes(book)).notes).toEqual(kinds.slice(1))
  expect(await files.keepNotes(book, kinds)).toBe(true)
  expect(JSON.parse(await readFile(fileOf(own), 'utf8')).notes).toEqual(kinds)
  await open().keepNotes(book, kinds.slice(2))
  expect((await files.notes(book)).notes).toEqual(kinds.slice(2))
})

it('retains edits in memory when a damaged original cannot be moved aside', async () => {
  const { own, open } = await start()
  const files = open()
  await mkdir(join(own, 'pdf-notes'), { recursive: true })
  await writeFile(fileOf(own), '{')
  vi.mocked(rename).mockRejectedValueOnce(new Error('Backup failed'))
  expect(await files.keepNotes(book, kinds)).toBe(false)
  expect((await files.notes(book)).notes).toEqual(kinds)
  expect(await readFile(fileOf(own), 'utf8')).toBe('{')
})

it('preserves an unread damaged file before accepting a direct save', async () => {
  const { own, open } = await start()
  const folder = join(own, 'pdf-notes')
  await mkdir(folder, { recursive: true })
  await writeFile(fileOf(own), '{')
  vi.mocked(rename).mockRejectedValueOnce(new Error('Backup failed'))
  expect(await open().keepNotes(book, kinds)).toBe(false)
  expect(await readFile(fileOf(own), 'utf8')).toBe('{')
  expect(await open().keepNotes(book, kinds)).toBe(true)
  const aside = (await readdir(folder)).find(name => name.startsWith(key + '.aside-'))
  expect(await readFile(join(folder, aside!), 'utf8')).toBe('{')
  expect((await open().notes(book)).notes).toEqual(kinds)
})

it.each(['cut', 'partial', 'healthy'])('reports a kept original once across two windows (%s)', async damage => {
  const { own, open } = await start()
  const files = open()
  await files.keepNotes(book, kinds)
  const whole = await readFile(fileOf(own), 'utf8')
  const text = damage === 'cut' ? whole.slice(0, whole.length / 2)
    : damage === 'partial' ? JSON.stringify({ notes: [kinds[0], null] }) : whole
  await writeFile(fileOf(own), text)
  const results = await Promise.all([files.notes(book), files.notes(book)])
  const kept = damage === 'healthy' ? kinds : damage === 'partial' ? [kinds[0]] : []
  expect(results[0]).toEqual({ notes: kept, carried: false, ...(damage !== 'healthy' && { damaged: true }) })
  expect(results[1]).toEqual({ notes: kept, carried: false })
  expect(await open().notes(book)).toEqual(results[1])
  const folder = join(own, 'pdf-notes')
  const backups = (await readdir(folder)).filter(name => name.startsWith(key + '.aside-'))
  expect(backups).toHaveLength(damage === 'healthy' ? 0 : 1)
  if (backups[0]) expect(await readFile(join(folder, backups[0]), 'utf8')).toBe(text)
})

it('reports damage found by an early save on the next read only', async () => {
  const { own, open } = await start()
  const files = open()
  await mkdir(join(own, 'pdf-notes'), { recursive: true })
  await writeFile(fileOf(own), '{')
  expect(await files.keepNotes(book, kinds)).toBe(true)
  expect(await files.notes(book)).toEqual({ notes: kinds, carried: false, damaged: true })
  expect(await files.notes(book)).toEqual({ notes: kinds, carried: false })
})

// The file changed: its notes are under the key it had, which only the path list still knows.
async function changed(where: 'own' | 'todays', name: string, text: string, saving = true) {
  const at = await start(saving)
  const folder = join(at[where], 'pdf-notes')
  await mkdir(folder, { recursive: true })
  await writeFile(fileOf(at[where], 'paths'), JSON.stringify({ [book.file]: { key, at: 1 } }))
  await writeFile(fileOf(at[where], name), text)
  const kept = async () => (await Promise.all((await readdir(folder)).map(file => readFile(join(folder, file), 'utf8')))).includes(text)
  return { files: at.open(), folder, kept, now: { ...book, key: other } }
}
const partial = () => JSON.stringify({ version: 1, key, notes: [kinds[0], null] })

it.each([
  ['own', key, '{', []], ['own', key, partial(), [kinds[0]]], ['own', 'paths', '{', []],
  ['todays', key, '{', []],
] as const)('says once that a changed file lost notes to damage in %s, %s (%#)', async (where, name, text, notes) => {
  const { files, folder, kept, now } = await changed(where, name, text)
  expect(await files.notes(now)).toEqual({ notes, carried: notes.length > 0, damaged: true })
  expect(await files.notes(now)).not.toHaveProperty('damaged')
  expect(await kept()).toBe(true)
  // Today's app owns its folder.
  if (where === 'todays') expect(await readdir(folder)).toEqual(expect.not.arrayContaining([expect.stringContaining('aside')]))
})

it.each([key, 'paths'])('says once that %s is damaged where nothing may be written, and leaves it', async name => {
  const { files, folder, kept, now } = await changed('own', name, '{', false)
  expect(await files.notes(now)).toEqual({ notes: [], carried: false, damaged: true })
  expect(await files.notes(now)).not.toHaveProperty('damaged')
  expect(await kept()).toBe(true)
  expect((await readdir(folder)).filter(file => file.includes('aside'))).toEqual([])
})

const one = { key: `7-${'ef'.repeat(16)}`, file: '/one.pdf' }
async function damagedList(where: 'own' | 'todays') {
  const at = await start()
  const folder = join(at[where], 'pdf-notes')
  await mkdir(folder, { recursive: true })
  await writeFile(fileOf(at[where], 'paths'), '{')
  return at
}

it('tells the changed PDF that the damaged path list cost it notes, not the one that has all of its own', async () => {
  const { own, open } = await damagedList('own')
  await writeFile(fileOf(own, one.key), JSON.stringify({ version: 1, key: one.key, notes: kinds.slice(0, 1) }))
  const files = open()
  expect(await files.notes(one)).toEqual({ notes: kinds.slice(0, 1), carried: false })
  expect(await files.notes({ ...book, key: other })).toEqual({ notes: [], carried: false, damaged: true })
  expect(await files.notes({ ...book, key: other })).not.toHaveProperty('damaged')
})

it('says nothing to the PDF whose save went over a damaged path list', async () => {
  const { open } = await damagedList('own')
  const files = open()
  expect(await files.keepNotes(one, kinds)).toBe(true)
  expect(await files.notes(one)).toEqual({ notes: kinds, carried: false })
})

it("says nothing of the older app's damaged path list, on this launch or the next", async () => {
  const { todays, open } = await damagedList('todays')
  for (let launch = 0; launch < 3; launch++) expect(await open().notes(book)).toEqual({ notes: [], carried: false })
  expect(await readFile(fileOf(todays, 'paths'), 'utf8')).toBe('{')
})
