import { flushKept, kept } from '@/models/kept'
import { onScopeReset, samePerson, scopedStore } from '@/models/scope'
import { call } from '@/services/platform'
import { newKey } from '@/services/core'
import { refresh } from './board'
import { asksNexus } from './text'

// What the person writes: the draft of each conversation and thread, and the posts on their way.

export interface Pending {
  key: string
  text: string
  channel: string
  /** The thread's root. */
  re?: string
  /** Nexus takes sessions here, so a mention asks it. */
  nexus?: boolean
  /** Files already uploaded. */
  attachments?: string[]
  failed?: string
  /** When the person sent it. */
  at: number
}

export const useDrafts = kept<string>('channel', { words: true })
/** By their key: kept until the Board has them, so a quit loses none, and each person has their own. */
export const usePosts = kept<Pending>('posts', { words: true })

/** What Nexus said to the last message of a thread that asked it, by the thread's root. */
export const useAsked = scopedStore<Record<string, { message: string; busy?: boolean; refused?: string; retry?: boolean }>>(() => ({}))

export async function askNexus(root: string, message: string) {
  useAsked.setState({ [root]: { message, busy: true } })
  const same = samePerson()
  const answer = await call('board.askNexus', { message }).catch(() => ({ refused: "Couldn't verify the session. Your message was posted.", retry: true }))
  if (!same()) return
  if ('refused' in answer) return useAsked.setState({ [root]: { message, ...answer } })
  useAsked.setState({ [root]: { message } })
  await refresh('session', root)
}

export const destination = (channel: string, re?: string) => `${channel}\n${re ?? ''}`
export const setDraft = (at: string, text: string) => useDrafts.put(at, text || undefined)

export async function post(pending: Pending) {
  const { key, text, channel, re, attachments, nexus } = pending
  const same = samePerson()
  usePosts.put(key, { ...pending, failed: undefined })
  flushKept()
  try {
    const posted = await call('board.post', { ...(re ? { re } : { channel }), text, key, attachments })
    // Somebody else is here now. For who wrote it, the next time asks again with the same key.
    if (!same()) return
    if (nexus && asksNexus(text)) void askNexus(re ?? posted.id, posted.id)
    // The list has it before the pending one goes, so it never blinks out.
    await Promise.allSettled([refresh('threads', channel), re ? refresh('thread', re) : undefined])
    if (same()) usePosts.put(key, undefined)
  } catch (error) {
    // Gone meanwhile: another window sent it.
    if (same() && usePosts.getState()[key]) usePosts.put(key, { ...pending, failed: (error as Error).message })
  }
}

export const send = (channel: string, text: string, re?: string, attachments?: string[], nexus?: boolean) => post({ key: newKey(), channel, text, re, attachments, nexus, at: Date.now() })
export const discard = (key: string) => usePosts.put(key, undefined)

/** The posts to one conversation or thread that are on their way or failed, the oldest first. */
export const pendingIn = (all: ReturnType<typeof usePosts.getState>, channel: string, re?: string): Pending[] =>
  Object.values(all)
    .filter((one): one is Pending => one?.channel === channel && one.re === re)
    .sort((a, b) => a.at - b.at)

/** How long a post goes out by itself after a quit. Later, the person says. */
const FRESH = 10 * 60_000
function goOn() {
  for (const one of Object.values(usePosts.getState())) {
    if (!one || one.failed) continue
    if (Date.now() - one.at < FRESH) void post(one)
    else usePosts.put(one.key, { ...one, failed: "No reply from Nexus. You can safely try again: it won't post twice." })
  }
}
onScopeReset(goOn)
// Channels may load once the person is known already.
goOn()
