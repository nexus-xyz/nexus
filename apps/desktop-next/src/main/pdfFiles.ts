import { chmod, mkdir, readFile, rename, rm, writeFile } from 'node:fs/promises'
import { basename, dirname, join } from 'node:path'
import { bounded, isNotesKey, type Note, noteOf } from '../shared/pdfNotes'

// What a person leaves in a PDF that is not in the file itself. The files are those of today's app (nexus #2510), in
// this app's own folder. What today's app kept is read when we have nothing yet, and never written.

const FILES = 500
type Kept = Record<string, { reading: unknown; at: number }>

/** The paths remembered, to find the notes of a file whose bytes changed. */
const PATHS = 2_000
const VERSION = 1
type Paths = Record<string, { key: string; at: number; id?: string }>
export interface NotesFor {
  key: string
  /** The file's own name for itself (`/ID`), which a copy keeps. */
  id?: string
  file: string
}

const isId = (id: unknown): id is string => typeof id === 'string' && /^[0-9a-f]{16,2048}$/.test(id)
const isPath = (file: unknown): file is string => typeof file === 'string' && file.length > 0 && file.length < 4096 && !file.includes('\0')

export function pdfFiles(own: string, todays: string, saving: boolean) {
  const readings = async (folder: string): Promise<Kept> => {
    try {
      const kept: unknown = JSON.parse(await readFile(join(folder, 'pdf-reading.json'), 'utf8'))
      return kept && typeof kept === 'object' && !Array.isArray(kept) ? (kept as Kept) : {}
    } catch {
      return {}
    }
  }
  let mine: Promise<Kept> | undefined
  let writing = Promise.resolve()
  /** One at a time: two windows with one file would each write over the other's. */
  const inTurn = <T>(work: () => Promise<T>): Promise<T> => {
    const done = writing.then(work)
    writing = done.then(() => {}, () => {})
    return done
  }
  /** Where nothing may be written, for as long as the app is open. */
  const unsaved = new Map<string, readonly Note[]>()
  const mineIn = join(own, 'pdf-notes')
  const theirsIn = join(todays, 'pdf-notes')
  return {
    async reading(file: unknown): Promise<unknown> {
      if (!isPath(file)) return null
      const known = await (mine ??= readings(own))
      const one = Object.hasOwn(known, file) ? known[file] : Object.entries(await readings(todays)).find(([path]) => path === file)?.[1]
      return one?.reading ?? null
    },
    async keepReading(file: unknown, reading: unknown): Promise<void> {
      if (!isPath(file) || !reading || typeof reading !== 'object' || JSON.stringify(reading).length > 2_000) return
      const known = await (mine ??= readings(own))
      const all: Kept = Object.fromEntries(
        [...Object.entries(known).filter(([path]) => path !== file), [file, { reading, at: Date.now() }] as const].sort(([, a], [, b]) => (a?.at ?? 0) - (b?.at ?? 0)).slice(-FILES),
      )
      mine = Promise.resolve(all)
      // An administrator may allow no file of the person's work here: then it lasts as long as the app is open.
      if (saving) await inTurn(() => writeWhole(join(own, 'pdf-reading.json'), JSON.stringify(all))).catch(() => {})
    },

    /** `carried`: they are of the file as it was before, so each passage has to be found again. */
    async notes(of: NotesFor): Promise<{ notes: Note[]; carried: boolean }> {
      const { key, id, file } = asked(of)
      if (!key || !file) return { notes: [], carried: false }
      const waiting = unsaved.get(key)
      if (waiting) return { notes: [...waiting], carried: false }
      return inTurn(async () => {
        for (const folder of [mineIn, theirsIn]) {
          const found = await readNotes(folder, key, folder === mineIn && saving)
          if (found) return { notes: found, carried: false }
        }
        for (const folder of [mineIn, theirsIn]) {
          const paths = await readPaths(folder)
          const before = Object.hasOwn(paths, file) ? paths[file] : undefined
          const same = id ? Object.values(paths).filter((one) => one?.id === id && one.key !== key).sort((a, b) => b.at - a.at)[0] : undefined
          for (const one of [before, same]) {
            const found = one && isNotesKey(one.key) && one.key !== key ? await readNotes(folder, one.key, false) : undefined
            if (found?.length) return { notes: found, carried: true }
          }
        }
        return { notes: [], carried: false }
      })
    },
    /** Answers whether they are there after a restart. */
    async keepNotes(of: NotesFor, some: unknown): Promise<boolean> {
      const { key, id, file } = asked(of)
      if (!key || !file || !Array.isArray(some)) return false
      const notes = bounded(some.flatMap((one) => noteOf(one) ?? []))
      if (!saving) {
        unsaved.set(key, notes)
        return false
      }
      return inTurn(async () => {
        const at = join(mineIn, `${key}.json`)
        // Notes that are all deleted leave no file, unless today's app would bring them back.
        if (!notes.length && !(await readNotes(theirsIn, key, false))) await rm(at, { force: true })
        else await writeWhole(at, notesText(key, notes))
        const list = join(mineIn, 'paths.json')
        const paths = await readPaths(mineIn)
        // A list that could not be read is kept too, never written over.
        if (!Object.keys(paths).length) await aside(list)
        const all = [...Object.entries(paths).filter(([path]) => path !== file), [file, { key, at: seconds(), ...(id && { id }) }] as const]
        await writeWhole(list, JSON.stringify(Object.fromEntries(all.sort(([, a], [, b]) => (a?.at ?? 0) - (b?.at ?? 0)).slice(-PATHS))))
        return true
      }).catch(() => false)
    },

    async imports(key: unknown): Promise<Imports> {
      if (!isNotesKey(key)) return NO_IMPORTS
      return (await readImports(own, key)) ?? (await readImports(todays, key)) ?? NO_IMPORTS
    },
    async keepImports(key: unknown, { imported, notNow }: { imported: readonly string[]; notNow: boolean }): Promise<void> {
      if (!isNotesKey(key) || !saving || !Array.isArray(imported)) return
      const text = JSON.stringify({ not_now: notNow === true, imported: imported.filter(isMark).slice(0, 50_000).sort() })
      await inTurn(() => writeWhole(join(own, 'pdf-imports', `${key}.json`), text)).catch(() => {})
    },
  }
}

interface Imports {
  imported: string[]
  notNow: boolean
}
const NO_IMPORTS: Imports = { imported: [], notNow: false }
const isMark = (id: unknown): id is string => typeof id === 'string' && id.length < 200
async function readImports(folder: string, key: string): Promise<Imports | undefined> {
  try {
    const { not_now, imported } = JSON.parse(await readFile(join(folder, 'pdf-imports', `${key}.json`), 'utf8')) as { not_now?: unknown; imported?: unknown }
    return { notNow: not_now === true, imported: Array.isArray(imported) ? imported.filter(isMark) : [] }
  } catch {
    return
  }
}

const seconds = () => Math.floor(Date.now() / 1000)
/** What the page says is checked: a key becomes a file's name. */
const asked = (of: NotesFor | undefined) => ({ key: isNotesKey(of?.key) ? of.key : undefined, id: isId(of?.id) ? of.id : undefined, file: isPath(of?.file) ? of.file : undefined })
const notesText = (key: string, notes: readonly Note[]) => JSON.stringify({ version: VERSION, key, notes })

/** Undefined: there are none. With `mend`, a file that does not read whole is moved aside, and what did read is written again. */
async function readNotes(folder: string, key: string, mend: boolean): Promise<Note[] | undefined> {
  const at = join(folder, `${key}.json`)
  let text: string
  try {
    text = await readFile(at, 'utf8')
  } catch {
    return
  }
  let kept: unknown[] | undefined
  try {
    const all = JSON.parse(text) as { version?: unknown; notes?: unknown }
    if ((all.version ?? VERSION) === VERSION && Array.isArray(all.notes)) kept = all.notes
  } catch {
    // Cut short, or no such file.
  }
  if (!kept) {
    if (mend) await aside(at)
    return
  }
  const notes = kept.flatMap((one) => noteOf(one) ?? [])
  if (mend && notes.length < kept.length && (await aside(at))) await writeWhole(at, notesText(key, notes)).catch(() => {})
  return bounded(notes)
}
async function readPaths(folder: string): Promise<Paths> {
  try {
    const all: unknown = JSON.parse(await readFile(join(folder, 'paths.json'), 'utf8'))
    return all && typeof all === 'object' && !Array.isArray(all) ? (all as Paths) : {}
  } catch {
    return {}
  }
}
/** Moves what could not be read out of the way, for good. */
async function aside(path: string): Promise<boolean> {
  const name = join(dirname(path), `${basename(path, '.json')}.aside-${seconds()}`)
  for (let n = 0; n < 100; n++) {
    const to = `${name}${n ? `-${n}` : ''}.json`
    if (await readFile(to).then(() => true, () => false)) continue
    return rename(path, to).then(() => true, () => false)
  }
  return false
}

/** Whole or not at all: a crash while writing leaves what was there. Only this user of the computer may read it. */
async function writeWhole(path: string, text: string) {
  try {
    await mkdir(join(path, '..'), { recursive: true })
    await writeFile(`${path}.new`, text, { mode: 0o600 })
    await chmod(`${path}.new`, 0o600)
    await rename(`${path}.new`, path)
  } catch (error) {
    await rm(`${path}.new`, { force: true }).catch(() => {})
    throw error
  }
}
