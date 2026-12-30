import { bounded, noteOf, type Note } from '@shared/pdfNotes'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import type { Params } from '@shared/contract'

interface FileNotes { key: string; id?: string; file: string }
export const retryAfter = (attempt: number) => Math.min(30_000, 1000 * 2 ** attempt)
export const NOTE_READ_ERROR = "Couldn't load your notes. New notes stay here until they can be saved."
const warned = new Set<string>()
export function readFailed(file: string) {
  if (warned.has(file)) return
  warned.add(file)
  notify(NOTE_READ_ERROR, { tone: 'error' })
}

export function readSucceeded(file: string) {
  warned.delete(file)
}
export const fileChanged = (error: unknown) => error instanceof Error && 'kind' in error && error.kind === 'changed'

/** The local edit wins a tie. Two edits can share the same second. */
export function mergeNotes(saved: readonly Note[], local: readonly Note[]) {
  const all = new Map<string, Note>()
  for (const note of [...saved, ...local]) {
    const before = all.get(note.id)
    if (!before || before.edited <= note.edited) all.set(note.id, note)
  }
  return bounded([...all.values()])
}

interface Writes { sent: number; pending: Set<Promise<unknown>> }
const writes = new Map<string, Writes>()

export function keepNotes(params: Params<'app.pdf.keepNotes'>) {
  let file = writes.get(params.file)
  if (!file) writes.set(params.file, file = { sent: 0, pending: new Set() })
  const { pending } = file
  file.sent++
  const saved = call('app.pdf.keepNotes', params)
  pending.add(saved)
  const settled = () => { pending.delete(saved) }
  void saved.then(settled, settled)
  return saved
}

export async function readNotes(of: FileNotes) {
  const file = writes.get(of.file)
  while (file?.pending.size) await Promise.allSettled(file.pending)
  const sent = file?.sent ?? 0
  const { notes, carried } = await call('app.pdf.notes', of)
  readSucceeded(of.file)
  return { of, notes: notes.flatMap(note => noteOf(note) ?? []), carried, sent }
}

interface Draft { notes: readonly Note[]; removed: ReadonlySet<string> }
const waiting = new Map<string, Draft>()

function applyDraft(saved: readonly Note[], draft: Draft) {
  return mergeNotes(saved.filter(note => !draft.removed.has(note.id)), draft.notes)
}

export function takeNotes(file: string, saved: readonly Note[]) {
  const draft = waiting.get(file)
  if (!draft) return
  waiting.delete(file)
  return applyDraft(saved, draft)
}

// A replacement reader supersedes both an older reader and its pending disk read.
export function borrowNotes(file: string, saved: readonly Note[], identity: () => Promise<FileNotes>) {
  const pending = waiting.get(file)
  if (!pending) return
  let draft = { ...pending }
  waiting.set(file, draft)
  const shown = applyDraft(saved, draft)
  return {
    get notes() { return applyDraft(saved, draft) },
    sending(some: readonly unknown[]) {
      if (waiting.get(file) !== draft) return
      const notes = bounded(some.flatMap(note => noteOf(note) ?? []))
      const removed = new Set(draft.removed)
      for (const note of [...shown, ...draft.notes]) removed.add(note.id)
      for (const note of notes) removed.delete(note.id)
      const sent = draft = { notes, removed }
      waiting.set(file, sent)
      return () => {
        if (waiting.get(file) !== sent) return false
        waiting.delete(file)
        return true
      }
    },
    finish() { if (waiting.get(file) === draft) saveWaiting(file, draft, identity) },
  }
}

/** Finish from the page's own bytes. The closed book no longer has them. */
export function finishNotes(file: string, local: readonly Note[], identity: () => Promise<FileNotes>, reading?: ReturnType<typeof readNotes>) {
  const pending = waiting.get(file)
  const draft = { notes: mergeNotes(pending?.notes ?? [], local), removed: pending?.removed ?? new Set<string>() }
  waiting.set(file, draft)
  saveWaiting(file, draft, identity, reading)
}

function saveWaiting(file: string, draft: Draft, identity: () => Promise<FileNotes>, reading?: ReturnType<typeof readNotes>) {
  let failures = 0
  let attempt = 0
  const finish = async () => {
    if (waiting.get(file) !== draft) return
    try {
      let loaded
      for (;;) {
        if (!reading) {
          const of = await identity()
          identity = async () => of
          reading = readNotes(of)
        }
        loaded = await reading
        if (waiting.get(file) !== draft) return
        if (loaded.sent === (writes.get(file)?.sent ?? 0)) break
        reading = undefined
      }
      const notes = applyDraft(loaded.notes, draft)
      const result = await keepNotes({ ...loaded.of, notes }).catch(() => undefined)
      if (waiting.get(file) !== draft) return
      if (result !== true && attempt < 3) {
        setTimeout(finish, retryAfter(attempt++))
      } else {
        // A false reply means the app kept a copy. No reply leaves this page as the only copy.
        if (result !== undefined) waiting.delete(file)
        if (!result) notify("These notes aren't saved. You lose them when Nexus closes.", { tone: 'error' })
      }
    } catch (error) {
      if (waiting.get(file) !== draft || fileChanged(error)) return
      readFailed(file)
      reading = undefined
      setTimeout(finish, retryAfter(failures++))
    }
  }
  void finish()
}
