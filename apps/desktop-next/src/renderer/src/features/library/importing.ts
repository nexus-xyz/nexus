import { isTable } from '@/lib/table'
import { loadAgain } from '@/lib/whenLoaded'
import { failed, notify, working } from '@/models/notices'
import { openOverlay } from '@/models/overlay'

// A CSV or Excel file as a new sheet. What reads the file loads with the first one.

/** The largest file, in bytes. */
export const MOST = 16 * 1024 * 1024
/** What shows such a file. */
export const loadTable = () => loadAgain(async () => ({ default: (await import('./sheet-files/Preview')).Preview }))

/** Makes a sheet of the file and opens it. Where the sheet can't have all of it, the person says yes first. */
export async function importTable(name: string, bytes: () => Promise<Uint8Array>): Promise<void> {
  const done = working('Importing…')
  try {
    const [{ makeSheet, readTable }, content] = await Promise.all([loadAgain(() => import('./sheet-files')), bytes()])
    const read = await readTable(name, content)
    if (read.notes.length) openOverlay('import-sheet', { name: name.slice(name.lastIndexOf('/') + 1), notes: read.notes, make: () => makeSheet(name, read) })
    else await makeSheet(name, read)
  } catch (error) {
    failed("Couldn't import the file")(error)
  } finally {
    done()
  }
}

/** The same with files from this device. */
export function importFiles(files: Iterable<File>) {
  const [file, ...more] = files
  if (!file) return
  if (more.length) return notify('One file at a time')
  if (!isTable(file.name)) return notify('A sheet is made from a CSV or Excel file (.csv, .tsv or .xlsx)')
  void importTable(file.name, async () => {
    if (file.size > MOST) throw new Error('A sheet is made from a file of at most 16 MB.')
    return new Uint8Array(await file.arrayBuffer())
  })
}
