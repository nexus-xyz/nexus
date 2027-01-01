import { cue } from '@/models/cue'
import { flushKept, kept } from '@/models/kept'
import { onScopeReset, samePerson, scopedStore } from '@/models/scope'
import { call } from '@/services/platform'
import { newKey } from '@/services/core'
import { refresh } from './board'
import { type Mention, shifted } from './mentions'
import { asksNexus } from './text'
import { queryClient } from '@/services/query'
import type { Intent } from './threadWork'
import { followAnswers } from './answers'

// What the person writes: the draft of each conversation and thread, and the posts on their way.

export interface Pending {
  key: string
  text: string
  channel: string
  /** The thread's root. */
  re?: string
  /** Nexus takes sessions here, so a mention asks it. */
  nexus?: Intent
  /** Files already uploaded. */
  attachments?: string[]
  failed?: string
  /** When the person sent it. */
  at: number
}

export const useMentions = kept<Mention[]>('channel-mentions', { words: true })
export const useDrafts = kept<string>('channel', { words: true })
/** By their key: kept until the Board has them, so a quit loses none, and each person has their own. */
export const usePosts = kept<Pending>('posts', { words: true })

/** What Nexus said to the last message of a thread that asked it, by the thread's root. */
interface Asked {
  message: string
  intent: Intent
  busy?: boolean
  refused?: string
  retry?: boolean
  connected?: string
}
export const useAsked = scopedStore<Record<string, Asked>>(() => ({}))

export async function askNexus(root: string, message: string, intent: Intent) {
  const attempt = { message, intent, busy: true }
  if (useAsked.getState()[root]?.busy) return
  useAsked.setState({ [root]: attempt })
  const same = samePerson()
  const answer = await import('./threadWork')
    .then(({ request }) => same() ? request(root, message, intent) : undefined)
    .catch(() => ({ refused: "Couldn't confirm the request. Your message was posted.", retry: true }))
  if (!same() || !answer || useAsked.getState()[root] !== attempt) return
  if ('refused' in answer) return useAsked.setState({ [root]: { message, intent, ...answer } })
  const { session } = answer
  useAsked.setState({ [root]: { message, intent, connected: session.id ?? undefined } })
  queryClient.setQueryData(['board', 'session', root], session)
  followAnswers(session, true)
  await refresh('thread', root)
}

export const destination = (channel: string, re?: string) => `${channel}\n${re ?? ''}`
export function setDraft(at: string, text: string, picked?: Mention, restore?: Mention[]) {
  const previous = useMentions.getState()[at]
  if (previous || picked || restore) {
    const spans = restore ?? shifted(useDrafts.getState()[at] ?? '', text, previous ?? [])
    if (picked) spans.push(picked)
    useMentions.put(at, spans.length ? spans : undefined)
  }
  useDrafts.put(at, text || undefined)
}

export async function post(pending: Pending, { opened, replay }: { opened?: (root: string) => void; replay?: boolean } = {}) {
  const { key, text, channel, re, attachments, nexus } = pending
  const same = samePerson()
  usePosts.put(key, { ...pending, failed: undefined })
  flushKept()
  try {
    const posted = await call('board.post', { ...(re ? { re } : { channel }), text, key, attachments })
    // Somebody else is here now. For who wrote it, the next time asks again with the same key.
    if (!same()) return
    if (!replay) cue('send')
    // A pre-upgrade outbox may hold a boolean. It contains no provider consent.
    if (nexus && typeof nexus === 'object' && asksNexus(text)) {
      const root = re ?? posted.id
      void askNexus(root, posted.id, nexus)
      if (!re) opened?.(root)
    }
    // The list has it before the pending one goes, so it never blinks out.
    await Promise.allSettled([refresh('threads', channel), re ? refresh('thread', re) : undefined])
    if (same()) usePosts.put(key, undefined)
  } catch (error) {
    // Gone meanwhile: another window sent it.
    if (same() && usePosts.getState()[key]) usePosts.put(key, { ...pending, failed: (error as Error).message })
  }
}

export const send = (channel: string, text: string, re?: string, attachments?: string[], nexus?: Intent, opened?: (root: string) => void) => post({ key: newKey(), channel, text, re, attachments, nexus, at: Date.now() }, { opened })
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
    if (Date.now() - one.at < FRESH) void post(one, { replay: true })
    else usePosts.put(one.key, { ...one, failed: "No reply from Nexus. You can safely try again: it won't post twice." })
  }
}
onScopeReset(goOn)
// Channels may load once the person is known already.
goOn()
