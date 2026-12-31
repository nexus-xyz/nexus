import { useMemo } from 'react'
import { kept } from './kept'

// What the person typed and did not send, by session (`home`, `schedule` and `ask` for a new one). Only the composer that owns a
// draft shows it, so a keystroke draws nothing else. This device keeps it (./kept.ts).

const NEW = new Set(['home', 'schedule', 'ask'])
/** `bot:<id>`: what the person writes to a bot (features/bots). It is no session, so nobody is asked whether it is gone. */
const drafts = kept<string>('draft', { words: true, session: (id) => (NEW.has(id) || id.startsWith('bot:') ? undefined : id) })
/** Who changes a draft now: the composer that shows it, or something else in this window. Neither: another window. */
let by: 'typing' | 'here' | 'sent' | undefined

function put(key: string, text: string, who: 'typing' | 'here' | 'sent') {
  if (readDraft(key) === text) return
  by = who
  drafts.put(key, text || undefined)
  by = undefined
}

export const readDraft = (key: string) => drafts.getState()[key] ?? ''
export const keepDraft = (key: string, text: string) => put(key, text, 'typing')
/** Puts text in a composer from outside: a queued message to change, a prompt from the library. */
export const writeDraft = (key: string, text: string) => put(key, text, 'here')
/** The words `sent` are on their way: they leave the box, whichever view shows it now. What was typed since stays. */
export function takeSent(key: string, sent: string) {
  const typed = readDraft(key)
  if (typed.startsWith(sent)) put(key, typed.slice(sent.length).trimStart(), 'sent')
}
/** Gives text back to a composer: under what is typed there, which stays. */
export function addToDraft(key: string, text: string) {
  const typed = readDraft(key)
  if (text) writeDraft(key, typed.trim() ? `${typed}\n\n${text}` : text)
}
/** The text of one box goes to another, under what is there. */
export function moveDraft(from: string, to: string) {
  const text = readDraft(from)
  put(from, '', 'sent')
  addToDraft(to, text)
}
/** The box `from` is the box `to` from now on, with the words and the cursor in it. No composer hears of it. */
export function renameDraft(from: string, to: string) {
  const text = readDraft(from)
  if (!text) return
  put(to, readDraft(to).trim() ? `${readDraft(to)}\n\n${text}` : text, 'typing')
  put(from, '', 'typing')
}
/** The composer that shows `key` hears of what it did not type. `here`: it came from this window, so the composer may take the focus. */
export const onDraft = (key: string, listener: (text: string, here: boolean) => void) =>
  drafts.subscribe((now, was) => now[key] !== was[key] && by !== 'typing' && listener(now[key] ?? '', by === 'here'))

const focus = new EventTarget()
/** Puts the cursor in the box of `key`, in the view that shows it, with what is typed there. */
export const focusDraft = (key: string) => void focus.dispatchEvent(new Event(key))
/** The composer that shows `key` takes the cursor when something asks for it ([`focusDraft`]). */
export function onFocusDraft(key: string, listener: () => void) {
  focus.addEventListener(key, listener)
  return () => focus.removeEventListener(key, listener)
}

/** Hears what the person types in the box of `key`, and nothing that came there another way. */
export const onTyped = (key: string, listener: (text: string) => void) =>
  drafts.subscribe((now, was) => now[key] !== was[key] && by === 'typing' && listener(now[key] ?? ''))

/** Whether the box of `key` holds just `text`. */
/** Whether something is typed there. For what shows no box. */
export const useDraft = (key: string) => drafts((all) => !!all[key]?.trim())
export const useHolds = (key: string, text: string | undefined) => drafts((all) => text !== undefined && (all[key] ?? '') === text)

// ---- Stashed drafts: texts the person parked to write something else. One stash for every session, newest first.

const STASH_MAX = 20
const STASH_CHARS = 20_000
export interface Stashed {
  id: string
  text: string
}
const useStash = kept<{ text: string; at: number }>('stash', { words: true })
const listed = (all: ReturnType<typeof useStash.getState>): Stashed[] =>
  Object.entries(all)
    .flatMap(([id, one]) => (one ? [{ id, ...one }] : []))
    .sort((a, b) => b.at - a.at)
export const stashed = () => listed(useStash.getState())
export function useStashed(): readonly Stashed[] {
  const all = useStash()
  return useMemo(() => listed(all), [all])
}

/** Parks `text`. */
export function stash(text: string) {
  if (!text.trim()) return
  const newest = stashed()
  useStash.putAll({
    ...Object.fromEntries(newest.slice(STASH_MAX - 1).map(({ id }) => [id, undefined])),
    [crypto.randomUUID()]: { text: text.slice(0, STASH_CHARS), at: Math.max(Date.now(), (useStash.getState()[newest[0]?.id ?? '']?.at ?? 0) + 1) },
  })
}
export const dropStashed = (id: string) => useStash.put(id, undefined)
/** Takes a draft back into the box `key`. What is typed there takes its place in the stash. */
export function restoreStashed(key: string, id: string) {
  const found = useStash.getState()[id]
  if (!found) return
  const typed = readDraft(key)
  dropStashed(id)
  stash(typed)
  writeDraft(key, found.text)
}

// ---- Stacked replies: passages of answers with the person's reply to each, sent with the next message.

export interface Reply {
  id: string
  quote: string
  text: string
}
const NO_REPLIES: readonly Reply[] = []
export const useReplies = kept<readonly Reply[]>('replies', { words: true, session: (id) => (NEW.has(id) ? undefined : id) })
export const repliesOf = (key: string) => useReplies.getState()[key] ?? NO_REPLIES
const keepReplies = (key: string, next: readonly Reply[]) => useReplies.put(key, next.length ? next : undefined)
export const addReply = (key: string, quote: string, text: string) => keepReplies(key, [...repliesOf(key), { id: crypto.randomUUID(), quote, text }])
export const dropReplies = (key: string, gone: readonly Reply[]) => keepReplies(key, repliesOf(key).filter((one) => !gone.some(({ id }) => id === one.id)))
