import { useEffect, useMemo } from 'react'
import { type CoreServerName, newKey } from '@/services/core'
import { beforeLeaving, type Unkept } from '@/services/leaving'
import { call } from '@/services/platform'
import { scopeKey, WITHOUT } from '@/models/account'
import { plainError } from '@/lib/errorWords'
import { flushKept, isWritten, kept, mayKeep } from '@/models/kept'
import { notify } from '@/models/notices'
import { filesOfStart, knownSession, type SentUp, startFiles, useCloudStarts } from '@/models/sessions'
import { onScopeReset, samePerson, scopedStore } from '@/models/scope'
import { ask } from '@/models/change'
import { useOutbox } from '@/models/sessions/outbox'

// The files of a message that is not sent yet, by draft. Their names are kept beside the draft's text (models/kept.ts)
// and their bytes by the platform (`app.draftFile.*`), so both are there after a reload. They go when the session has the
// message or the file is removed. They go to the server when the message is sent (`uploadAttachment`), in pieces.

interface Entry {
  id: string
  name: string
  type: string
  size: number
  /** Kept too: a start asked again after a quit names the same files, so it is the same start (models/change.ts). */
  uploaded?: SentUp['uploaded']
}
/** What this window holds of one file. */
interface Held {
  file?: Blob
  /** A picture to show in its chip. */
  preview?: string
  uploading?: boolean
  error?: string
}
export type Attachment = Entry & Held

export const MAX_FILES = 10
export const MAX_FILE = 100 * 1024 * 1024
export const MAX_TOTAL = 200 * 1024 * 1024
/** What a cloud session takes: so many pictures and as many other files, each so large, and all of them together. */
const CLOUD_COUNT = 8
const CLOUD_FILE = 5 * 1024 * 1024
const CLOUD_TOTAL = 20 * 1024 * 1024
/** A picture longer than this is made smaller before it goes. */
const MAX_SIDE = 2048
/** The most bytes of a file in one `uploadAttachment`, before base64 (protocol `UploadAttachmentArgs.data`). */
export const UPLOAD_CHUNK = 512 * 1024
/** How long an uploaded file counts as still there. The servers keep one for a day. */
const UPLOADED = 12 * 60 * 60_000
const PICTURES = new Set(['image/png', 'image/jpeg', 'image/webp'])

/** A message that is being edited is not kept, so neither are its files. */
const passing = (draft: string) => draft.startsWith('edit:')
const useList = kept<Entry[]>('files', { words: true, session: (draft) => (draft === 'home' || draft === 'schedule' || draft === 'ask' || passing(draft) ? undefined : filesOfStart(draft)) })
// The files of a cloud start's first message are kept until its agent runs.
useCloudStarts.subscribe((now, was) => {
  for (const session of Object.keys(was)) if (!now[session]) clearFiles(startFiles(session))
})
// Before the store starts over, which forgets them.
onScopeReset((first) => {
  // What they attached before the app knew them is theirs, and is written now that it has a place.
  if (first) return void Object.values(useList.getState()).forEach((all) => all?.forEach(({ id }) => { const file = useBytes.getState()[id]?.file; if (file) void keep(id, file) }))
  Object.values(useBytes.getState()).forEach(({ preview }) => preview && URL.revokeObjectURL(preview))
  loading.clear()
})
const useBytes = scopedStore<Readonly<Record<string, Held>>>(() => ({}), { early: true })
const hold = (id: string, more: Held) => useBytes.setState({ [id]: { ...useBytes.getState()[id], ...more } })

const joined = (entries: readonly Entry[] | undefined, bytes: Readonly<Record<string, Held>>): Attachment[] => (entries ?? []).map((one) => ({ ...one, ...bytes[one.id] }))
export const filesOf = (draft: string) => joined(useList.getState()[draft], useBytes.getState())
export const useHasFiles = (draft: string) => useList((all) => !!all[draft]?.length)
export function useFiles(draft: string): Attachment[] {
  const entries = useList((all) => all[draft])
  const bytes = useBytes()
  // What an earlier window attached, or another one now.
  useEffect(() => {
    sweepOnce()
    for (const { id, type } of entries ?? []) void load(id, type)
  }, [entries])
  return useMemo(() => joined(entries, bytes), [entries, bytes])
}

const put = (draft: string, entries: Entry[]) => {
  const value = entries.length ? entries : undefined
  if (!passing(draft)) return useList.put(draft, value)
  const next = { ...useList.getState() }
  if (value) next[draft] = value
  else delete next[draft]
  useList.setState(next, true)
}

/** Whether a message box or a message on its way has the file. */
const isNamed = (id: string) => Object.values(useList.getState()).some((all) => all?.some((one) => one.id === id)) || Object.values(useOutbox.getState()).some((one) => one?.files?.some((file) => file.id === id))
/** The bytes stay on this device while something has the file. */
function dropBytes(id: string) {
  const scope = scopeKey()
  if (scope !== undefined && !isNamed(id)) void call('app.draftFile.drop', { scope, id })
}
let whose = scopeKey()
// A message that is with its session needs them no more. One that comes back to a box does, in this window or another one.
useOutbox.subscribe((now, was) => {
  if (scopeKey() !== whose) return void (whose = scopeKey())
  const files = Object.keys(was).flatMap((id) => (now[id] ? [] : (was[id]?.files ?? [])))
  if (files.length === 0) return
  const same = samePerson()
  setTimeout(() => same() && files.forEach(({ id }) => dropBytes(id)), 2_000)
})

export function removeFile(draft: string, id: string) {
  const preview = useBytes.getState()[id]?.preview
  if (preview) URL.revokeObjectURL(preview)
  put(draft, (useList.getState()[draft] ?? []).filter((one) => one.id !== id))
  const { [id]: _, ...rest } = useBytes.getState()
  useBytes.setState(rest, true)
  dropBytes(id)
}
/** The files of one box go to another. */
export function moveFiles(from: string, to: string) {
  const files = useList.getState()[from]
  if (!files) return
  put(to, [...(useList.getState()[to] ?? []), ...files])
  put(from, [])
}
/** Files that the servers have, back in a message box: what a message did not take with it. */
export const giveFiles = (draft: string, files: readonly SentUp[]) => put(draft, [...(useList.getState()[draft] ?? []), ...files])
export function clearFiles(draft: string) {
  for (const { id } of filesOf(draft)) removeFile(draft, id)
}

/** What the page can draw. Another picture, such as a HEIC that did not turn into a JPEG, shows as a file. */
const DRAWN = new Set(['image/png', 'image/jpeg', 'image/webp', 'image/gif', 'image/avif', 'image/bmp', 'image/svg+xml', 'image/x-icon'])
const previewOf = (file: Blob) => (DRAWN.has(file.type) ? URL.createObjectURL(file) : undefined)
const GONE = 'This file is no longer available. Remove it and attach it again.'
const isUp = ({ uploaded }: Entry) => !!uploaded && Date.now() - uploaded.at < UPLOADED
const loading = new Map<string, Promise<void>>()
/** Reads the bytes of a kept file into this window. */
function load(id: string, type: string): Promise<void> {
  const scope = scopeKey()
  if (useBytes.getState()[id]?.file || scope === undefined) return Promise.resolve()
  let reading = loading.get(id)
  if (!reading) {
    const read = async () => {
      // Another window may still be writing it.
      for (let left = 10; left > 0; left--) {
        // One that was attached before the person signed in is where they had no account.
        const mine = await call('app.draftFile.read', { scope, id }).catch(() => null)
        const data = mine ?? (scope === WITHOUT ? null : await call('app.draftFile.read', { scope: WITHOUT, id }).catch(() => null))
        // Another person now, or the file was removed meanwhile.
        if (scopeKey() !== scope || !Object.values(useList.getState()).some((all) => all?.some((one) => one.id === id))) return
        if (data) {
          if (mine) stored.add(id)
          const file = new Blob([data], { type })
          if (!mine) void keep(id, file).then(() => call('app.draftFile.drop', { scope: WITHOUT, id }))
          return hold(id, { file, preview: previewOf(file), error: undefined })
        }
        await new Promise((go) => setTimeout(go, 500))
      }
      // One that the server has needs no bytes here.
      if (!Object.values(useList.getState()).some((all) => all?.some((one) => one.id === id && isUp(one)))) hold(id, { error: GONE })
    }
    reading = read().finally(() => loading.delete(id))
    loading.set(id, reading)
  }
  return reading
}

/** The files whose bytes this device has. */
const stored = new Set<string>()
async function keep(id: string, file: Blob) {
  const scope = scopeKey()
  if (scope === undefined || !(await mayKeep())) return
  if (await call('app.draftFile.keep', { scope, id, data: await file.arrayBuffer() }).catch(() => false)) stored.add(id)
  // Removed or sent while it was being written.
  if (scopeKey() === scope && !isNamed(id)) dropBytes(id)
}

/** A storage that never answers is one that does not have it. */
const PATIENCE = 20_000
beforeLeaving(async () => {
  const held = Object.entries(useList.getState()).flatMap(([draft, all]) => (all ?? []).map(({ id, name }) => ({ draft, id, name, file: useBytes.getState()[id]?.file })))
  // Without its bytes it is in the storage, or was gone before.
  const left = await Promise.all(held.map(async ({ draft, id, name, file }): Promise<Unkept[]> => {
    if (!file) return []
    // The storage can have been full, and the first try may still be under way.
    if (!passing(draft) && !stored.has(id)) await Promise.race([keep(id, file), new Promise((late) => setTimeout(late, PATIENCE))])
    return !passing(draft) && stored.has(id) && isWritten('files', draft) ? [] : [{ name, file }]
  }))
  return left.flat()
})

let swept: string | undefined
function sweepOnce() {
  const scope = scopeKey()
  if (scope === undefined || swept === scope) return
  swept = scope
  const named = [...Object.values(useList.getState()).flatMap((all) => all ?? []), ...Object.values(useOutbox.getState()).flatMap((one) => one?.files ?? [])].map(({ id }) => id)
  void call('app.draftFile.sweep', { scope, keep: named }).catch(() => {})
}

export const sizeText = (bytes: number) => (bytes < 1024 ? `${bytes} B` : bytes < 1024 * 1024 ? `${Math.round(bytes / 1024)} KB` : `${(bytes / 1024 / 1024).toFixed(1)} MB`)

/** Why `file` cannot join the others, in words. */
export function refusal(file: { name: string; size: number }, others: readonly { size: number }[]): string | undefined {
  if (others.length >= MAX_FILES) return `A message can have up to ${MAX_FILES} files.`
  if (file.size > MAX_FILE) return `${file.name} is over 100 MB.`
  if (others.reduce((sum, one) => sum + one.size, file.size) > MAX_TOTAL) return 'These files are over 200 MB together.'
  if (file.size === 0) return `${file.name} is empty.`
  return undefined
}

const DATA_FILE = /\.(csv|tsv|json|txt|md|markdown|xlsx)$/i
const CLOUD_PICTURES = new Set(['image/png', 'image/jpeg', 'image/webp', 'image/gif'])

/** A program that the person added as an agent gets text alone. */
export const OWN_NO_FILES = "Your own agents can't take files yet."
/** Nexus, the person's own agent, reads words. */
export const NEXUS_NO_FILES = 'Nexus takes no files. Start a new session to send them.'

/** Why a cloud session cannot take the file, short enough for its chip. The server's own rules. */
export function cloudRefusal({ name, type, size }: { name: string; type: string; size: number }): string | undefined {
  if (type === 'application/pdf' || /\.pdf$/i.test(name)) return "PDFs don't work in cloud sessions yet"
  if (!CLOUD_PICTURES.has(type) && !DATA_FILE.test(name)) return "This kind of file doesn't work in cloud sessions yet"
  return size > CLOUD_FILE ? 'Over 5 MB, too large for a cloud session' : undefined
}

/** Why a message with these files cannot go to a cloud session, in words. The chips say which one it is. */
export function cloudStop(files: readonly { name: string; type: string; size: number }[]): string | undefined {
  const no = files.filter(cloudRefusal).length
  if (no > 0) return no === 1 && files.length === 1 ? 'Remove the file to send your message.' : `Remove the ${no === 1 ? 'file' : 'files'} marked in red to send your message.`
  const pictures = files.filter(({ type }) => type.startsWith('image/')).length
  if (pictures > CLOUD_COUNT) return `A message to a cloud session can have up to ${CLOUD_COUNT} images. Remove some to send it.`
  if (files.length - pictures > CLOUD_COUNT) return `A message to a cloud session can have up to ${CLOUD_COUNT} files besides images. Remove some to send it.`
  if (files.reduce((sum, { size }) => sum + size, 0) > CLOUD_TOTAL) return 'These files are over 20 MB together, too much for a cloud session. Remove some to send it.'
  return undefined
}

/** A large picture, made smaller. Anything that cannot be read stays as it is. */
async function smaller(file: File): Promise<Blob> {
  if (!PICTURES.has(file.type)) return file
  const picture = await createImageBitmap(file).catch(() => undefined)
  if (!picture) return file
  const scale = MAX_SIDE / Math.max(picture.width, picture.height)
  if (scale >= 1) return file
  const canvas = new OffscreenCanvas(Math.round(picture.width * scale), Math.round(picture.height * scale))
  canvas.getContext('2d')!.drawImage(picture, 0, 0, canvas.width, canvas.height)
  return canvas.convertToBlob({ type: file.type, quality: 0.92 })
}

const HEIC = /\.hei[cf]$/i
const isHeic = (file: File) => /^image\/hei[cf]/i.test(file.type) || HEIC.test(file.name)

/**
 * A HEIC or HEIF picture, such as a Mac screenshot or an iPhone photo, as a JPEG: Chromium cannot draw HEIC and agents
 * cannot read it. Safari draws it itself; the app asks main. One that cannot be read stays as it is.
 */
export async function asJpeg(file: File): Promise<File> {
  if (!isHeic(file)) return file
  const drawn = await createImageBitmap(file).catch(() => undefined)
  let jpeg: Blob | null
  if (drawn) {
    const canvas = new OffscreenCanvas(drawn.width, drawn.height)
    canvas.getContext('2d')!.drawImage(drawn, 0, 0)
    drawn.close()
    jpeg = await canvas.convertToBlob({ type: 'image/jpeg', quality: 0.92 }).catch(() => null)
  } else {
    const data = await call('app.jpegOf', { data: await file.arrayBuffer() }).catch(() => null)
    jpeg = data && new Blob([data], { type: 'image/jpeg' })
  }
  if (!jpeg) return file
  const name = HEIC.test(file.name) ? file.name.replace(HEIC, '.jpg') : `${file.name || 'picture'}.jpg`
  return new File([jpeg], name, { type: 'image/jpeg', lastModified: file.lastModified })
}

export async function addFiles(draft: string, given: Iterable<File>) {
  // Said once each, however many files were given.
  const refused = new Set<string>()
  for (const original of given) {
    const file = await asJpeg(original)
    const blob = await smaller(file)
    const to = knownSession(draft.replace(/^edit:/, ''))
    const no = to?.server === 'nexus' ? NEXUS_NO_FILES : to?.row.customAgent ? OWN_NO_FILES : refusal({ name: file.name, size: blob.size }, filesOf(draft))
    if (no) {
      if (!refused.has(no)) notify(no, { tone: 'error' })
      refused.add(no)
      continue
    }
    const id = newKey()
    const type = blob.type || 'application/octet-stream'
    hold(id, { file: blob, preview: previewOf(blob) })
    put(draft, [...(useList.getState()[draft] ?? []), { id, name: file.name || 'pasted', type, size: blob.size }])
    if (!passing(draft)) void keep(id, blob)
  }
}

// apply, not a spread: a spread walks the typed array through its iterator, and a 512 KiB piece took about 11 ms in
// Electron's V8 instead of about 1.4 ms, some 2 s of a busy page for a 100 MB file.
function base64(bytes: Uint8Array): string {
  let text = ''
  for (let at = 0; at < bytes.length; at += 0x8000) text += String.fromCharCode.apply(null, bytes.subarray(at, at + 0x8000) as unknown as number[])
  return btoa(text)
}

/** Sends one file to the server, in pieces, and answers its id. */
export async function sendFile(server: CoreServerName, session: string | null, file: { name: string; type: string; size: number; file: Blob }): Promise<string> {
  const id = newKey()
  let attachment: string | null | undefined
  for (let at = 0; at < file.size; at += UPLOAD_CHUNK) {
    const bytes = new Uint8Array(await file.file.slice(at, at + UPLOAD_CHUNK).arrayBuffer())
    const done = at + UPLOAD_CHUNK >= file.size
    const answer = await ask(server, 'uploadAttachment', { session, upload: id, name: file.name, mediaType: file.type, data: base64(bytes), done })
    attachment = answer.attachment
  }
  if (!attachment) throw new Error("The file didn't upload. Try again.")
  return attachment
}

export interface Uploaded {
  files: readonly SentUp[]
  ids: string[]
  /** The message has them: they leave the box, and what was added since stays. */
  sent(): void
}

/** Sends the draft's files, in order. Throws with the chip that failed marked. */
export async function upload(draft: string, server: CoreServerName, session: string | null): Promise<Uploaded> {
  const files: SentUp[] = []
  const same = samePerson()
  for (const entry of useList.getState()[draft] ?? []) {
    const { id, name, type, size, uploaded } = entry
    if (uploaded?.server === server && uploaded.session === session && isUp(entry)) {
      files.push({ id, name, type, size, uploaded })
      continue
    }
    await load(id, type)
    const { file } = useBytes.getState()[id] ?? {}
    if (!file) throw new Error(`${name}: ${GONE}`)
    hold(id, { uploading: true, error: undefined })
    try {
      const up = { server, session, id: await sendFile(server, session, { name, type, size, file }), at: Date.now() }
      if (!same()) throw new Error('You switched accounts. Attach the file again.')
      hold(id, { uploading: false })
      put(draft, (useList.getState()[draft] ?? []).map((one) => (one.id === id ? { ...one, uploaded: up } : one)))
      files.push({ id, name, type, size, uploaded: up })
    } catch (error) {
      if (same()) hold(id, { uploading: false, error: error instanceof Error ? error.message : String(error) })
      throw error
    }
  }
  flushKept()
  return { files, ids: files.map(({ uploaded }) => uploaded.id), sent: () => same() && files.forEach(({ id }) => removeFile(draft, id)) }
}

/** A message stays in its box with its files, because one of them did not go up. Said where nothing else says it. */
export const notUploaded = (error: unknown) => notify("Your message wasn't sent", { tone: 'error', description: plainError(error instanceof Error ? error.message : String(error)).words })

/** The server refused the message, maybe for one of its files: the next try sends them again. */
export const uploadAgain = (draft: string) => put(draft, (useList.getState()[draft] ?? []).map(({ uploaded: _, ...one }) => one))
