// In a browser the files of unsent messages are in IndexedDB, under the person's scope (the installed app: main's
// draftFiles.ts). Best effort: where there is none, or it is full, a file is lost on reload and nothing else.

const OLD = 60 * 60 * 1000
type Row = { data: ArrayBuffer; at: number }

async function inStore<T>(mode: IDBTransactionMode, work: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const open = indexedDB.open('nexus-drafts', 1)
  open.onupgradeneeded = () => void open.result.createObjectStore('files')
  const db = await new Promise<IDBDatabase>((done, fail) => ((open.onsuccess = () => done(open.result)), (open.onerror = () => fail(open.error))))
  try {
    const transaction = db.transaction('files', mode)
    const request = work(transaction.objectStore('files'))
    return await new Promise<T>((done, fail) => ((transaction.oncomplete = () => done(request.result)), (transaction.onabort = () => fail(transaction.error))))
  } finally {
    db.close()
  }
}
const key = (scope: string, id: string) => [scope, id]
const under = (scope: string) => IDBKeyRange.bound([scope], [scope, []])

export const keepFile = ({ scope, id, data }: { scope: string; id: string; data: ArrayBuffer }) =>
  inStore('readwrite', (store) => store.put({ data, at: Date.now() } satisfies Row, key(scope, id))).then(
    () => true,
    () => false,
  )
export const readKept = ({ scope, id }: { scope: string; id: string }) =>
  inStore<Row | undefined>('readonly', (store) => store.get(key(scope, id))).then(
    (row) => row?.data ?? null,
    () => null,
  )
export const dropKept = ({ scope, id }: { scope: string; id: string }) => inStore('readwrite', (store) => store.delete(key(scope, id))).catch(() => {})
/** The files of every scope that `theirs` names. */
export async function dropFilesOf(theirs: (scope: string) => boolean): Promise<void> {
  try {
    for (const [scope, id] of (await inStore('readonly', (store) => store.getAllKeys())) as [string, string][]) if (theirs(scope)) await dropKept({ scope, id })
  } catch {
    // No storage, then nothing to drop.
  }
}
export async function sweepKept({ scope, keep }: { scope: string; keep: string[] }) {
  const named = new Set(keep)
  try {
    for (const [, id] of (await inStore('readonly', (store) => store.getAllKeys(under(scope)))) as [string, string][]) {
      if (named.has(id)) continue
      const row = await inStore<Row | undefined>('readonly', (store) => store.get(key(scope, id)))
      if (row && Date.now() - row.at > OLD) await dropKept({ scope, id })
    }
  } catch {
    // No storage, then nothing to sweep.
  }
}
