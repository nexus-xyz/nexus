import { bounded, noteOf, type Note } from '@shared/pdfNotes'
import { beforeLeaving, waits } from '@/models/leaving'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import type { Params } from '@shared/contract'

interface FileNotes { key: string; id?: string; file: string }
export const retryAfter = (attempt: number) => Math.min(30_000, 1000 * 2 ** attempt)
const NOTE_READ_ERROR = "Couldn't load your notes. New notes stay here until they can be saved."
const warned = new Set<string>()
export function readFailed(file: string) {
  if (warned.has(file)) return
  warned.add(file)
  notify(NOTE_READ_ERROR, { tone: 'error' })
}

/** The local edit wins a tie. Two edits can share the same second. */
export function mergeNotes(saved: readonly Note[], local: readonly Note[]) {
  const all = new Map<string, Note>()
  for (const note of [...saved, ...local]) {
    const before = all.get(note.id)
    if (!before || before.edited <= note.edited) all.set(note.id, note)
  }
  return bounded([...all.values()])
}

/** An open notebook of `file`. `waiting` is set while something of it waits, or did not reach the disk. */
export interface Holder { readonly file: string; readonly waiting?: string; leave(): Promise<string | undefined> }
export const holders = new Set<Holder>()
const pending = new Set<Promise<unknown>>()
/** The last notes sent of each file that are not on disk yet, also of a tab that is gone. */
const unkept = new Map<string, Params<'app.pdf.keepNotes'>>()
export const tellWaiting = () => waits(!!(pending.size || unkept.size || waiting.size) || [...holders].some((one) => one.waiting))

export function keepNotes(params: Params<'app.pdf.keepNotes'>) {
  unkept.set(params.file, params)
  const saved = call('app.pdf.keepNotes', params)
  pending.add(saved)
  tellWaiting()
  void saved
    .then((result) => { if (result !== false && unkept.get(params.file) === params) unkept.delete(params.file) }, () => {})
    .finally(() => { pending.delete(saved); tellWaiting() })
  return saved
}

beforeLeaving(async () => {
  const leave = () => Promise.all([...holders].map((one) => one.leave()))
  await leave()
  await Promise.all([...waiting.values()].map((draft) => draft.finish()))
  await Promise.allSettled(pending)
  // Once more: a write that was under way and was refused has made its tab wait again.
  const left = await leave()
  // Once more for what a closed tab sent and the disk refused. An open tab holds newer notes of its file than these.
  const open = new Set([...holders].map((one) => one.file))
  const closed = [...unkept.values()].filter(({ file }) => !open.has(file))
  await Promise.all(closed.map((params) => keepNotes(params).catch(() => false)))
  const drafts = [...waiting].flatMap(([file, draft]) => (draft.kept ? [] : [file]))
  return new Set([...left.filter((file) => file !== undefined), ...unkept.keys(), ...drafts]).size
})

export async function readNotes(of: FileNotes) {
  const { notes, carried, damaged } = await call('app.pdf.notes', of)
  if (damaged) notify("Couldn't read all your notes. Nexus kept the damaged file.", { tone: 'error' })
  warned.delete(of.file)
  return { of, notes: notes.flatMap(note => noteOf(note) ?? []), carried }
}

// A quick reopen can claim a closed tab's edits while its read is still in flight.
interface Draft { notes: readonly Note[]; finish(): Promise<void>; kept?: boolean }
const waiting = new Map<string, Draft>()
export function takeNotes(file: string) {
  const draft = waiting.get(file)
  waiting.delete(file)
  return draft?.notes
}

/** Finish from the page's own bytes. The closed book no longer has them. */
export function finishNotes(file: string, local: readonly Note[], identity: () => Promise<FileNotes>, reading?: ReturnType<typeof readNotes>) {
  const edits = mergeNotes(waiting.get(file)?.notes ?? [], local)
  let running: Promise<void> | undefined
  const draft: Draft = { notes: edits, finish: () => (running ??= attemptSave().finally(() => { running = undefined; tellWaiting() })) }
  waiting.set(file, draft)
  tellWaiting()
  let failures = 0
  let attempt = 0
  const attemptSave = async () => {
    if (waiting.get(file) !== draft) return
    try {
      if (!reading) {
        const of = await identity()
        identity = async () => of
        reading = readNotes(of)
      }
      const loaded = await reading
      if (waiting.get(file) !== draft) return
      const notes = mergeNotes(loaded.notes, edits)
      const result = await keepNotes({ ...loaded.of, notes }).catch(() => undefined)
      if (waiting.get(file) !== draft) return
      draft.kept = result === true || result === 'notes-only'
      if (result !== true && attempt < 3) {
        setTimeout(draft.finish, retryAfter(attempt++))
      } else {
        // A false reply means the app kept a copy. No reply leaves this page as the only copy.
        if (result !== undefined) waiting.delete(file)
        if (!result) notify("These notes aren't saved. You lose them when Nexus closes.", { tone: 'error' })
      }
    } catch {
      if (waiting.get(file) !== draft) return
      readFailed(file)
      reading = undefined
      setTimeout(draft.finish, retryAfter(failures++))
    }
  }
  void draft.finish()
}
