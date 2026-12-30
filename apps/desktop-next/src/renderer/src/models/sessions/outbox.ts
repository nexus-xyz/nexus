import { useCallback, useSyncExternalStore } from 'react'
import { useShallow } from 'zustand/react/shallow'
import type { StoredEvent } from '@shared/nexus-kit/protocol/types'
import { turnOfKey } from '@shared/nexus-agent/words'
import { unanswered } from '@/services/unanswered'
import { core, type CoreServerName, newKey } from '@/services/core'
import { ask } from '../change'
import { cue } from '../cue'
import { addToDraft } from '../drafts'
import { flushKept, kept } from '../kept'
import { navigate, useNavigation } from '../navigation'
import { failed, notify } from '../notices'
import { onScopeReset, scopedStore } from '../scope'
import { waits } from './cloudStarts'
import { knownSession } from './lists'
import { sessionOf } from './sidebar'
import { lastSeen, liveNow } from './live'
import { keepWaited, of as waitedOf } from './waited'
import { afterStop, onStop, sentAfterStop, stopComes, stopsOf, tracked } from './stopHold'

// Messages on their way to a session. One is kept on this device before it goes out, until the session has it: closing
// the view, a reload or a quit loses nothing. It keeps its key while no answer came, so it never arrives twice.

/** A file the server has, as the message box shows it. */
export interface SentUp {
  id: string
  name: string
  type: string
  size: number
  /** Who has the whole file, and its id there. */
  uploaded: { server: CoreServerName; session: string | null; id: string; at: number }
}

export interface Unsent {
  session: string
  server: CoreServerName
  /** Kept privately until the accompanying files and receipts are ready. */
  preparing?: true
  /** The key of this try. */
  key: string
  text: string
  /** Uploaded files that go with it. */
  attachments: string[]
  /** The same files with their names, to give back to the message box. */
  files?: readonly SentUp[]
  /** For the turn under way: the agent reads it at its next step. */
  now?: boolean
  /** A turn runs, so it goes to the queue, which has a place of its own. */
  queues?: boolean
  /** It only asks to go on with a turn. When the engine did that by itself first, it is taken back, or the agent would be asked twice. */
  goesOn?: boolean
  /** First the session goes back to before this event: the message replaces the one there. */
  rewind?: number
  /** Whether it went out with the word for when it is read. A server takes a key again only with the same call. */
  says?: boolean
  /** `held`: one before it has no answer yet, so it has not left this device. `back`: the session is not there for this
   *  person, so it goes to the session's message box, the next time that shows (features/composer/returned.ts). */
  state: 'held' | 'sending' | 'sent' | 'unanswered' | 'failed' | 'back'
  /** Held, and since then it does not follow by itself: a Stop came, or it is from long ago. It goes after a message the person sends later. */
  paused?: number
  /** The person pressed Stop while it was on its way. Without an answer it waits for them, and does not go again by itself. */
  stopped?: number
  error?: string
  /** The server's id for its turn, once it answered. */
  turn?: string
  /** When it was sent, by this computer's clock: the server's is not known yet after a reload. It is the order of the messages. */
  at: number
  /** When it last went out, if that was later: held before, or tried again. */
  went?: number
  /** The last event then, in a session that was open. Its own event comes later. */
  after?: number
}

export const useOutbox = kept<Unsent>('unsent', { words: true, session: (_, { session }) => session })
const change = (id: string, next: Partial<Unsent>) => {
  const one = useOutbox.getState()[id]
  if (one) useOutbox.put(id, { ...one, ...next })
}

/** How long a message goes out by itself after a quit or a lost connection. Later, the person says. */
const FRESH = 10 * 60_000

/** Messages between the queue and the turn under way. The queue does not show them for that moment. */
interface Going {
  session: string
  text: string
  turn?: string
}
export const useGoing = scopedStore<{ all: readonly Going[] }>(() => ({ all: [] }))
/** `queue` without what is on its way into the turn. */
export function withoutGoing<T extends { turn: string; text: string }>(session: string, queue: readonly T[]): readonly T[] {
  const going = useGoing.getState().all.filter((one) => one.session === session)
  if (going.length === 0) return queue
  const hidden = new Set(going.map((one) => (one.turn ? queue.find(({ turn }) => turn === one.turn) : queue.findLast(({ text }) => same(text, one.text)))))
  return queue.filter((one) => !hidden.has(one))
}

/** Messages for the turn under way whose agent takes none before the turn ends. The queue says so. */
export const useMustWait = scopedStore<Readonly<Record<string, true>>>(() => ({}))

/** After "Send now" on `message`: such an agent leaves it first in the queue, and no answer says so. */
export function seeMustWait(session: string, message: string) {
  const turn = liveNow(session)?.turn
  if (turn === undefined) return
  // The queue without it can come after the answer.
  setTimeout(() => {
    const now = liveNow(session)
    if (now?.turn === turn && now.queue.some((one) => one.turn === message && !one.held)) useMustWait.setState({ [message]: true })
  }, 2_000)
}

/** Whether one call says when a message is read (`delivery`). An older server queues it first (`intoTurn`). */
const saysWhen = (server: CoreServerName) => !!core(server).hello()?.features?.includes('messageDelivery')

/** Sends a queued message into the turn under way. Refused, it stays in the queue, and the person is told. */
async function intoTurn(server: CoreServerName, session: string, message: string, key: string, show: () => void): Promise<void> {
  try {
    await ask(server, 'changeQueuedMessage', { session, message, change: { kind: 'sendNow' }, idempotencyKey: `${key}:now` })
    // The queue without it can come after the answer.
    setTimeout(show, 2_000)
  } catch (error) {
    show()
    await new Promise((done) => setTimeout(done, 500))
    // The turn ended first, and the message started the next one.
    if (liveNow(session)?.queue.some(({ turn }) => turn === message)) failed("The agent can't take your message right now. It will be sent after this turn.")(error)
  }
}

type Extra = Pick<Partial<Unsent>, 'preparing' | 'attachments' | 'files' | 'now' | 'queues' | 'goesOn' | 'rewind' | 'after' | 'key'>
/** Sends a message. `refused`: nothing was changed and nothing is kept, because the session could not go back to the
 *  message it replaces. Whoever sent it still has the words. */
export async function post(session: string, text: string, { attachments = [], key: id = newKey(), ...more }: Extra = {}): Promise<'sent' | 'waits' | 'refused'> {
  const server = knownSession(session)?.server
  if (more.preparing && server !== 'local') return 'refused'
  if (!server) {
    useOutbox.put(id, { session, server: 'local', key: id, text, attachments, files: more.files, state: 'back', at: Date.now() })
    tellBack(text)
    return 'refused'
  }
  const before = unsentOf(session)
  // One that replaces an older message takes the session back first. It is not the next in a line.
  const later = more.rewind === undefined && before.some(([, one]) => onItsWay(one) || (one.state === 'held' && !one.paused))
  // Two in one moment keep their order.
  const at = Math.max(Date.now(), (before.at(-1)?.[1].at ?? 0) + 1)
  useOutbox.put(id, { session, server, key: id, text, attachments, ...more, state: later ? 'held' : 'sending', at })
  flushKept()
  if (more.preparing) return 'waits'
  cue('send', session)
  if (later) return 'waits'
  return deliver(id, true)
}

/** Only the owner of a verified enqueue can release it. A restart uses the same id. */
export function releasePost(id: string) {
  const entry = useOutbox.getState()[id]
  if (!entry?.preparing) return
  const { preparing: _, ...one } = entry
  useOutbox.put(id, one)
  flushKept()
  cue('send', one.session)
  return one.state === 'held' ? Promise.resolve('waits' as const) : deliver(id)
}

const tellBack = (text: string) =>
  notify('This session is no longer available', { tone: 'error', stays: true, description: "Your message wasn't sent.", action: { label: 'Copy message', run: () => void navigator.clipboard.writeText(text).then(() => notify('Copied the message'), failed("Couldn't copy the message")) } })
/** The session is not there: what was on its way with `id`, and what waited behind it, comes back in its order. */
function sendBack(id: string, session: string) {
  const all = unsentOf(session).filter(([other, { state }]) => other === id || state === 'held')
  useOutbox.putAll(Object.fromEntries(all.map(([other, one]) => [other, { ...one, state: 'back', error: undefined, paused: undefined }])))
  flushKept()
  tellBack(all.map(([, { text }]) => text).join('\n\n'))
}
/** Whether something came back for the message box of `session`. */
export const useCameBack = (session: string) => useOutbox((all) => Object.values(all).some((one) => one?.session === session && one.state === 'back'))
/** What came back to `session`, the oldest first. */
export const cameBack = (session: string) => unsentOf(session).filter(([, { state }]) => state === 'back')

/** `first`: whoever sent it waits for the answer. On a later try nobody does. */
async function deliver(id: string, first = false): Promise<'sent' | 'waits' | 'refused'> {
  const one = useOutbox.getState()[id]
  if (!one || one.preparing) return 'sent'
  const { session, server, key, text, attachments } = one
  change(id, { state: 'sending', error: undefined, paused: undefined, stopped: undefined })
  try {
    if (one.rewind !== undefined) {
      try {
        await ask(server, 'rewindSession', { session, to: one.rewind, idempotencyKey: `${key}:rewind` })
      } catch (error) {
        // Then these words are nowhere else: they stay in the transcript, with Try again and Edit.
        if (unanswered(error) || !first) throw error
        if (!useOutbox.getState()[id]) return 'refused'
        useOutbox.put(id, undefined)
        failed("Couldn't change the message")(error)
        return 'refused'
      }
      // Another person now, whose session this is not.
      if (!useOutbox.getState()[id]) return 'sent'
      change(id, { rewind: undefined })
    }
    const stops = afterStop(session)
    if (stops) await stops
    // Somebody else is signed in by now: it waits for its own person, and never goes out as another one's.
    if (!useOutbox.getState()[id]) return 'sent'
    const before = stopsOf(session)
    const going: Going = { session, text }
    const show = () => useGoing.setState(({ all }) => ({ all: all.filter((one) => one !== going) }))
    if (one.now) useGoing.setState(({ all }) => ({ all: [...all, going] }))
    const says = one.says ?? saysWhen(server)
    change(id, { says })
    const send = ask(server, 'sendSessionMessage', { session, text, ...(attachments.length && { attachments }), ...(says && { delivery: one.now ? 'steer' : 'wait' }), idempotencyKey: key })
    const through = one.now
      ? send.then(({ queued, turn }) => {
          going.turn = turn
          // After a Stop pressed meanwhile it waits for the person, with the others.
          if (!queued || stopsOf(session) !== before) return show()
          if (says) return (useMustWait.setState({ [turn]: true }), show())
          return intoTurn(server, session, turn, key, show)
        }, show)
      : send
    tracked(session, through)
    const { queued, turn } = await send
    if (queued && one.goesOn) {
      useOutbox.put(id, undefined)
      // Refused: its own turn began already.
      await ask(server, 'changeQueuedMessage', { session, message: turn, change: { kind: 'cancel' }, idempotencyKey: `${key}:cancel` }).catch(() => {})
      return 'sent'
    }
    if (queued) {
      if (knownSession(session)?.row.where.kind === 'cloud') keepWaited(session, { turn, text, ...(one.files?.length && { files: one.files.map(({ name }) => name) }) })
      waits(session, [{ turn, text }])
      useOutbox.put(id, undefined)
    }
    else {
      change(id, { state: 'sent', turn })
      // Its event takes its place. With nobody looking, nothing waits for that.
      setTimeout(() => useOutbox.put(id, undefined), 30_000)
    }
    // The person went on after a Stop: what it held follows.
    if (stopsOf(session) === before) letGo(session, one.went ?? one.at)
    await through
    if (queued && !one.now) await sentAfterStop(session, turn)
    return 'sent'
  } catch (error) {
    const unsure = unanswered(error)
    // The session has it all the same: its event came first.
    if (!useOutbox.getState()[id]) return 'sent'
    if ((error as { code?: string }).code === 'session_not_found') {
      sendBack(id, session)
      return 'waits'
    }
    if (unsure && waitsAfterStop(id)) return 'waits'
    change(id, { state: unsure ? 'unanswered' : 'failed', error: (error as { code?: string }).code === 'idempotency_key_reused' ? 'This message was already sent with different words. Try again adds this one too.' : error instanceof Error ? error.message : String(error) })
    if (sessionOf(useNavigation.getState().route) !== session)
      notify(unsure ? 'No reply yet to a message you sent' : "A message wasn't sent", { tone: 'error', stays: true, description: text.slice(0, 120), action: { label: 'Open', run: () => navigate('session', { session }) } })
    if (unsure) onceUp(id, server)
    return 'waits'
  }
}

/** Sends it again after the next connection, with the same key. Until then the person can. */
function onceUp(id: string, server: CoreServerName) {
  let next = false
  const stop = core(server).statusChanges(({ kind }) => {
    // The first call says how it is now.
    if (!next) return void (next = true)
    if (kind !== 'up') return
    stop()
    again(id)
  })
}
/** A Stop came after `id`, and nobody knows whether the server has it. Sent again now, it could start the agent. */
function waitsAfterStop(id: string): boolean {
  const { stopped } = useOutbox.getState()[id] ?? {}
  if (stopped) change(id, { state: 'held', paused: stopped, error: undefined })
  return !!stopped
}
/** The server's queue has one that waits here after a Stop: its answer was lost, and not the message. */
export function seesStopped(session: string, queue: readonly { turn: string; text: string }[]) {
  const known = new Set(waitedOf(session).map(({ turn }) => turn))
  const found = queue.filter(({ turn }) => !known.has(turn))
  for (const [id, { state, stopped, text }] of unsentOf(session)) {
    const at = state === 'held' && stopped ? found.findIndex((one) => same(one.text, text)) : -1
    if (at < 0) continue
    keepWaited(session, found.splice(at, 1)[0]!)
    useOutbox.put(id, undefined)
  }
}
function again(id: string) {
  const one = useOutbox.getState()[id]
  if (one && onItsWay(one) && Date.now() - (one.went ?? one.at) < FRESH) void deliver(id)
}

/** "Try again". After a refusal it is a new try, and after no answer still the same one. It goes out now, so from now
 *  on it also goes again by itself (`FRESH`). */
export function retryMessage(id: string) {
  change(id, { went: Date.now(), ...(useOutbox.getState()[id]?.state === 'failed' && { key: newKey() }) })
  void deliver(id)
}
export const discardMessage = (id: string) => useOutbox.put(id, undefined)
/** "Send now" on a held message: the person says that it does not wait for the one before it. */
export function sendHeld(id: string) {
  if (useOutbox.getState()[id]?.state !== 'held') return
  release(id)
}
/** Takes a message back to change it: its words go to the message box, and its files are the answer. */
export function takeBack(id: string): Unsent | undefined {
  const one = useOutbox.getState()[id]
  if (!one) return undefined
  addToDraft(one.session, one.text)
  discardMessage(id)
  return one
}

/** The person's messages to `session` that are on their way, the oldest first. */
export const unsentOf = (session: string): [string, Unsent][] =>
  Object.entries(useOutbox.getState())
    .flatMap(([id, one]): [string, Unsent][] => (one?.session === session && !one.preparing ? [[id, one]] : []))
    .sort(([, a], [, b]) => a.at - b.at)

/** Out, and nobody answered yet. */
const onItsWay = ({ state }: Unsent) => state === 'sending' || state === 'unanswered'

/** A held message goes out now. The messages the transcript has by now are older than it. */
function release(id: string) {
  const one = useOutbox.getState()[id]!
  change(id, { went: Date.now(), after: lastSeen(one.session) ?? one.after, queues: !one.now && liveNow(one.session)?.turn !== undefined })
  void deliver(id)
}

// Each message waits here until the one before it is with the session, so they arrive in their order, also when an answer
// is lost. After a refusal the person decides about the refused one first: Try again, Edit or Discard. Each lets the next go.
const releasing = new Set<string>()
function next() {
  const heads = new Map<string, string | undefined>()
  for (const one of Object.values(useOutbox.getState())) if (one?.state === 'held' && !heads.has(one.session)) {
    const line = unsentOf(one.session)
    const at = line.findIndex(([, { state, paused }]) => state === 'held' && !paused)
    heads.set(one.session, at < 0 || line.some(([, other]) => onItsWay(other)) || line.slice(0, at).some(([, { state }]) => state === 'failed') ? undefined : line[at]![0])
  }
  for (const id of heads.values()) {
    if (id === undefined || releasing.has(id)) continue
    releasing.add(id)
    const go = () => {
      releasing.delete(id)
      const now = useOutbox.getState()[id]
      if (now?.state === 'held' && !now.paused) release(id)
    }
    // In one window: the others hear of it a moment later.
    if (typeof navigator !== 'undefined' && navigator.locks) void navigator.locks.request(`nexus.held.${id}`, { ifAvailable: true }, async (mine) => {
      if (!mine) {
        // Another window sends it, or it went out a moment ago and was held since: then it goes once the lock is free.
        await new Promise((done) => setTimeout(done, 1_000))
        releasing.delete(id)
        return next()
      }
      go()
      await new Promise((done) => setTimeout(done, 1_000))
    })
    else queueMicrotask(go)
  }
}
useOutbox.subscribe(next)

// What was held when the person pressed Stop starts no turn by itself.
onStop((session) => {
  const now = Date.now()
  // All at once: with only the first one paused, the next would go.
  useOutbox.putAll(Object.fromEntries(unsentOf(session).flatMap(([id, one]): [string, Unsent][] => {
    if (one.state === 'held') return [[id, { ...one, paused: now }]]
    if (one.state === 'unanswered') return [[id, { ...one, state: 'held', paused: now, stopped: now, error: undefined }]]
    return one.state === 'sending' ? [[id, { ...one, stopped: now }]] : []
  })))
  // The page can close right after it.
  flushKept()
})

const isPaused = ({ state, paused }: Unsent) => state === 'held' && !!paused
/** The person went on at `at`: what a Stop before that held on this device follows, in its order. */
function letGo(session: string, at: number) {
  for (const [id, one] of unsentOf(session)) if (isPaused(one) && at > one.paused!) change(id, { paused: undefined })
}
/** The person let `message` of the queue go, with Resume or Send now. The session has not seen what waits here, so it goes once that one is on its way. */
export async function followSent(session: string, message: string) {
  if (!unsentOf(session).some(([, one]) => isPaused(one))) return
  const before = stopsOf(session)
  for (let n = 0; n < 50; n++) {
    const now = liveNow(session)
    // Its turn begins a moment after it left the queue. Sent before that, these would show in the transcript first, and then in the queue.
    if (!now?.queue.some(({ turn }) => turn === message) && (!now || now.turn !== undefined || n >= 10)) break
    await new Promise((done) => setTimeout(done, 100))
  }
  if (stopsOf(session) === before) letGo(session, Date.now())
}
/** The first message that waits on this device since a Stop, and how many do. */
export const pausedHere = (session: string): { first?: string; count: number } => {
  const all = unsentOf(session).filter(([, one]) => isPaused(one))
  return { first: all[0]?.[0], count: all.length }
}
export const usePausedHere = (session: string) => useOutbox(useShallow(() => pausedHere(session)))

/** The app quits and stops this computer's agents, which is a Stop of each session: no message goes out after it. */
export const holdAll = async () => {
  const here = Object.values(useOutbox.getState()).flatMap((one) => (one?.server === 'local' ? [one.session] : []))
  await Promise.all([...new Set(here)].map(stopComes))
}

/** The messages to `session` that wait on this device, in their order. */
export const useHeldBack = (session: string): readonly string[] => useOutbox(useShallow(() => unsentOf(session).flatMap(([id, { state }]) => (state === 'held' ? [id] : []))))
/** One of them. `refused`: the message before it was not sent, and the person decides about that one first. */
export const useHeldMessage = (id: string): { one: Unsent; refused: boolean } | undefined =>
  useOutbox(useShallow((all) => {
    const one = all[id]
    return one && { one, refused: Object.values(all).some((other) => other?.session === one.session && other.state === 'failed' && other.at < one.at) }
  }))

/** A message that is on its way: since when, and whether its server can be reached now. */
export function useOnItsWay(id: string): { server: CoreServerName; at: number; up: boolean } | undefined {
  const one = useOutbox((s) => s[id])
  const server = one?.server
  const up = useSyncExternalStore(
    useCallback((changed: () => void) => (server ? core(server).statusChanges(changed) : () => {}), [server]),
    () => !!server && core(server).status().kind === 'up',
  )
  return one && { server: one.server, at: one.went ?? one.at, up }
}

/** What nexus-workbench writes under a message that came with files. */
const NOTE = "\n\nAttached files (on this session's computer):"
const same = (said: unknown, text: string) => typeof said === 'string' && (said === text || said.startsWith(text + NOTE))

/** Refused, held here or back: the session does not have it. One that went out before a Stop can be there. */
const out = ({ state, stopped }: Unsent) => state !== 'failed' && (state !== 'held' || !!stopped) && state !== 'back'
/** Which message on its way `event` is. */
export function arrived(event: StoredEvent, waiting: readonly [string, Unsent][]): string | undefined {
  // A message's event may name no turn. Then the start of the turn the server answered says that the session has it.
  if (event.event.kind === 'turnStart') {
    const { turnId } = event.event
    return waiting.find(([, one]) => out(one) && one.turn === turnId)?.[0]
  }
  if (event.event.kind !== 'user') return undefined
  // Each tab has its own list of what happened with Nexus, so a place in one says nothing in another. The key names the
  // turn, also of one that showed as not sent and arrived after all. A tab that read the answer first gave it a name of its own.
  const nexus = waiting.find(([, one]) => one.server === 'nexus' && one.state !== 'held' && (event.turn === turnOfKey(one.key) || (out(one) && event.turn?.startsWith('k') && Date.parse(event.at) >= one.at - 3_000 && same(event.event.kind === 'user' && event.event.text, one.text))))
  if (nexus) return nexus[0]
  // One that joined the turn under way can name that turn, and not its own: then its words say it.
  return waiting.find(([, one]) => out(one) && one.server !== 'nexus' && (one.turn && event.turn && !one.now ? one.turn === event.turn : one.after !== undefined && event.seq > one.after && same(event.event.text, one.text)))?.[0]
}

// What an earlier run left: the server says whether it has it.
onScopeReset(() => {
  // The oldest first: the storage has them in no order.
  for (const [id, one] of Object.entries(useOutbox.getState()).sort(([, a], [, b]) => (a?.at ?? 0) - (b?.at ?? 0))) {
    if (!one || one.preparing || one.state === 'failed' || one.state === 'back') continue
    if (one.state === 'sent') useOutbox.put(id, undefined)
    else if (one.state === 'held') change(id, { paused: one.paused ?? (Date.now() - one.at >= FRESH ? Date.now() : undefined) })
    else if (waitsAfterStop(id)) continue
    else if (Date.now() - (one.went ?? one.at) < FRESH) void deliver(id)
    else change(id, { state: 'unanswered' })
  }
})
