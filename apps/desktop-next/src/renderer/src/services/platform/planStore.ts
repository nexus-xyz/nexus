// Where this browser keeps a person's Claude sign-in (./planKeep.ts). It is a part of its own, because the sign-out only
// deletes, and must not wait for a file from the network to do that.

export interface PlanRow {
  key: CryptoKey
  iv: Uint8Array<ArrayBuffer>
  sealed: ArrayBuffer
}
const STORE = 'claude'

export async function inStore<T>(mode: IDBTransactionMode, work: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const open = indexedDB.open('nexus-plans', 1)
  open.onupgradeneeded = () => void open.result.createObjectStore(STORE)
  const db = await new Promise<IDBDatabase>((done, fail) => ((open.onsuccess = () => done(open.result)), (open.onerror = () => fail(open.error))))
  try {
    const transaction = db.transaction(STORE, mode)
    const request = work(transaction.objectStore(STORE))
    return await new Promise<T>((done, fail) => ((transaction.oncomplete = () => done(request.result)), (transaction.onabort = () => fail(transaction.error))))
  } finally {
    db.close()
  }
}
/** `failed` is told: the person must know that it is still there. */
export const dropPlan = (person: string): Promise<void> => inStore('readwrite', (store) => store.delete(person)).then(() => {})
