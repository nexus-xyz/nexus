import type { Api } from '@shared/contract'
import type { Note } from '@shared/pdfNotes'
import { mayWrite } from '../persist'

// In a browser the notes of a PDF are in IndexedDB, by the hash of the file's bytes (the installed app: main's
// pdfFiles.ts). A file that changed takes over the notes of the one that had its name. Each person has a database of
// their own, which a sign-out deletes (services/forgetPerson.ts).

interface Row {
  key: string
  id?: string
  file: string
  notes: readonly Note[]
  at: number
}

const databaseOf = (person: string) => `nexus-pdf/${person}`

async function inStore<T>(person: string, mode: IDBTransactionMode, work: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const open = indexedDB.open(databaseOf(person), 1)
  open.onupgradeneeded = () => void open.result.createObjectStore('notes', { keyPath: 'key' })
  const db = await new Promise<IDBDatabase>((done, fail) => ((open.onsuccess = () => done(open.result)), (open.onerror = () => fail(open.error))))
  try {
    const transaction = db.transaction('notes', mode)
    const request = work(transaction.objectStore('notes'))
    return await new Promise<T>((done, fail) => ((transaction.oncomplete = () => done(request.result)), (transaction.onabort = () => fail(transaction.error))))
  } finally {
    db.close()
  }
}

export const readPdfNotes = async (person: string, { key, id, file }: Api['app.pdf.notes']['params']): Promise<Api['app.pdf.notes']['result']> => {
  const all = await inStore<Row[]>(person, 'readonly', (store) => store.getAll()).catch(() => [])
  const newest = (rows: Row[]) => rows.sort((a, b) => b.at - a.at)[0]
  const own = all.find((row) => row.key === key)
  const before = own ?? newest(all.filter((row) => row.file === file)) ?? (id ? newest(all.filter((row) => row.id === id)) : undefined)
  return { notes: [...(before?.notes ?? [])], carried: !own && !!before?.notes.length }
}
export const keepPdfNotes = async (person: string, of: Api['app.pdf.keepNotes']['params']): Promise<boolean> => {
  // The page here still sends the whole list. A change is refused, so its writer keeps it.
  if (!('notes' in of)) throw new Error('PDF note changes are not kept in a browser yet')
  const { key, id, file, notes } = of
  return (
    mayWrite() &&
    inStore(person, 'readwrite', (store) => store.put({ key, id, file, notes, at: Date.now() } satisfies Row)).then(
      () => true,
      () => false,
    )
  )
}
/** They signed out. */
export const dropPdfNotes = (person: string): Promise<void> =>
  new Promise((done) => {
    try {
      const gone = indexedDB.deleteDatabase(databaseOf(person))
      gone.onsuccess = gone.onerror = gone.onblocked = () => done()
    } catch {
      // No storage, then nothing to drop.
      done()
    }
  })
