import { MAX_FILE } from '@shared/rest/board'
import { failed, notify } from '@/models/notices'
import { samePerson, scopedStore } from '@/models/scope'
import { beforeLeaving } from '@/services/leaving'
import { call } from '@/services/platform'

// The files that wait in a message box, by where they will be posted, and how a posted one is saved.

export interface Waiting {
  name: string
  /** Undefined while it goes up. */
  id?: string
  key: number
}

export const useFiles = scopedStore<Record<string, readonly Waiting[]>>(() => ({}))
let next = 0
// Their names are only here.
beforeLeaving(async () => Object.values(useFiles.getState()).flatMap((files) => files.map(({ name }) => ({ name: `${name} (in Channels)` }))))

const change = (at: string, to: (files: readonly Waiting[]) => Waiting[]) => useFiles.setState((all) => ({ [at]: to(all[at] ?? []) }))
export const dropFile = (at: string, key: number) => change(at, (files) => files.filter((file) => file.key !== key))
export const clearFiles = (at: string) => change(at, () => [])

const read = (file: File) =>
  new Promise<string>((done, fail) => {
    const reader = new FileReader()
    reader.onload = () => done(String(reader.result).slice(String(reader.result).indexOf(',') + 1))
    reader.onerror = () => fail(reader.error ?? new Error("Couldn't read the file."))
    reader.readAsDataURL(file)
  })

/** The most files the Board takes on one message. */
const FILES = 10

export function attach(at: string, files: Iterable<File>) {
  for (const file of files) {
    if ((useFiles.getState()[at]?.length ?? 0) >= FILES) {
      notify(`A message can have up to ${FILES} files`, { description: "The other files weren't added." })
      return
    }
    if (file.size > MAX_FILE) {
      notify(`${file.name} is over 4 MB`, { description: 'A file can be 4 MB at most.' })
      continue
    }
    const current = samePerson()
    const key = ++next
    change(at, (all) => [...all, { name: file.name, key }])
    void read(file)
      .then(async (data) => {
        if (!current() || !useFiles.getState()[at]?.some((one) => one.key === key)) return
        const { id } = await call('board.upload', { name: file.name, type: file.type || 'application/octet-stream', data })
        if (current()) change(at, (all) => all.map((one) => (one.key === key ? { ...one, id } : one)))
      })
      .catch((error) => {
        if (!current()) return
        dropFile(at, key)
        failed(`Couldn't attach ${file.name}`)(error)
      })
  }
}

export async function download(id: string, name: string) {
  const current = samePerson()
  try {
    const { data } = await call('board.download', { id })
    if (current()) await call('app.saveFile', { name, data })
  } catch (error) {
    if (current()) failed(`Couldn't download ${name}`)(error)
  }
}
