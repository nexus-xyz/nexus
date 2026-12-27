import { keepThenStop } from '@shared/stop'
import { core } from '@/services/core'
import type { HeldBy } from '@shared/nexus-kit/protocol/types'
import { ask, inSession } from '../change'
import { bySession, kept } from '../kept'
import { failed, notify } from '../notices'
import { knownSession } from './lists'
import { liveNow } from './live'
import { endStopping } from './stopping'

// The window's side of Stop (@shared/stop holds what waits). Going on lets the held messages follow, except those the
// person held themselves and those they are changing. Only a computer's engine: Gateway keeps them itself.
//
// A server with `queueHeldBy` does all of that by itself, and says who holds each message. What this file does then is
// only for what an older one left: the notes of this device about who held what.

/** The messages the person is changing now. Their hold is the edit's, not a paused queue. */
export const editingNow = new Set<string>()
/** Whether the session's server keeps the waiting messages itself and says who holds them. */
export const saysHolder = (session: string): boolean => {
  const known = knownSession(session)
  return !!known && !!core(known.server).hello()?.features?.includes('queueHeldBy')
}

/** The turns the person held with "Hold back", by session, on a server that does not say it. Going on leaves them. */
const byPerson = kept<string[]>('held', { session: bySession })
export function heldByPerson(session: string, turn: string, held: boolean) {
  const rest = (byPerson.getState()[session] ?? []).filter((one) => one !== turn)
  const next = held ? [...rest, turn] : rest
  byPerson.put(session, next.length ? next : undefined)
}

export const isNoted = (session: string, turn: string) => !!byPerson.getState()[session]?.includes(turn)
export interface Holds {
  turn: string
  held: boolean
  heldBy?: HeldBy | null
}
const theirs = ({ turn, heldBy }: Holds, noted: readonly string[]) => (heldBy != null && heldBy !== 'engine') || noted.includes(turn)
const NONE: readonly string[] = []
/** Whether the person paused the message themselves. A holder that this version does not know counts as a person. */
export const isTheirs = (session: string, one: Holds) => theirs(one, byPerson.getState()[session] ?? NONE)
export function useTheirs(session: string): (one: Holds) => boolean {
  const noted = byPerson((all) => all[session] ?? NONE)
  return (one) => theirs(one, noted)
}

const again = new Set<string>()
/**
 * Holds again what the person held, once the engine let it go. It forgets who held a message when a turn is stopped, and
 * then sends all that waited after the person's next message (nexus-workbench/src/kept_line.rs, `take_back_line`).
 *
 * A newer engine is told once, also of one that it says to hold itself: an older one had not written down whose hold it
 * was. From then on it knows, and the note goes.
 */
export function holdAgain(session: string, queue: readonly Holds[]) {
  const says = saysHolder(session)
  for (const { turn, held, heldBy } of queue) {
    if (!isNoted(session, turn) || again.has(turn) || editingNow.has(turn)) continue
    if (says && (heldBy === 'person' || knownSession(session)?.server !== 'local')) {
      heldByPerson(session, turn, false)
      continue
    }
    if (knownSession(session)?.server !== 'local' || (held && !says)) continue
    again.add(turn)
    void inSession(session, 'changeQueuedMessage', { message: turn, change: { kind: 'hold', held: true } })
      .then(() => says && heldByPerson(session, turn, false), () => {})
      .finally(() => again.delete(turn))
  }
}

/** Sends on their way, which may queue a message, and Stops on their way. */
const sending = new Map<string, Set<Promise<unknown>>>()
const stopping = new Map<string, Promise<void>>()
const stops = new Map<string, number>()
/** How many Stops of `session` were pressed: a message on its way sees by it that one came. */
export const stopsOf = (session: string) => stops.get(session) ?? 0
const heard = new Set<(session: string) => void>()
/** Told as Stop is pressed, before the server is. */
export const onStop = (listener: (session: string) => void) => void heard.add(listener)

/** A send of `session`. A Stop meanwhile holds what it queues too. */
export function tracked(session: string, send: Promise<unknown>) {
  const all = sending.get(session) ?? new Set()
  sending.set(session, all.add(send))
  void send.catch(() => {}).finally(() => all.delete(send))
}
/** Resolves once a Stop of `session` has gone out. A message of the person's does not overtake it. */
export const afterStop = (session: string) => stopping.get(session)

/** A Stop of `session` comes. Resolves once what is on its way has arrived, or after a moment. */
export async function stopComes(session: string): Promise<void> {
  stops.set(session, stopsOf(session) + 1)
  for (const tell of heard) tell(session)
  await Promise.race([Promise.allSettled(sending.get(session) ?? []), new Promise((done) => setTimeout(done, 1500))])
}

/** Stops the turn, or restarts the agent: the waiting messages stay. */
export function stop(session: string, restart = false): Promise<void> {
  const comes = stopComes(session)
  const server = knownSession(session)?.server
  const act = restart
    ? () => inSession(session, 'stopSession', { restart: true }).then(() => {}, failed("Couldn't restart the agent"))
    : () => inSession(session, 'interruptSession', {}).then(() => {}, (error: unknown) => (endStopping(session), failed("Couldn't stop the agent")(error)))
  if (server !== 'local') return act()
  const run: Promise<void> = comes
    .then(() => keepThenStop(core(server), session, act))
    .then((held) => void (held || notify("Couldn't pause a queued message", { tone: 'error', stays: true, description: 'It may be sent when the agent stops.' })))
    .finally(() => stopping.get(session) === run && stopping.delete(session))
  stopping.set(session, run)
  return run
}

/** What a Stop, or a turn that ended badly, holds: everything held that the person neither held nor is changing. */
const paused = (session: string) => (liveNow(session)?.queue ?? []).filter((one) => one.held && !one.error && !editingNow.has(one.turn) && !isTheirs(session, one))

/** The person went on with `first`: what waits for them follows it. */
export function goOn(session: string, first: string) {
  if (knownSession(session)?.server !== 'local') return
  heldByPerson(session, first, false)
  if (saysHolder(session)) return
  for (const { turn } of paused(session)) if (turn !== first) void inSession(session, 'changeQueuedMessage', { message: turn, change: { kind: 'hold', held: false } }).catch(() => {})
}

/** A message the person sends after a Stop goes first, and the held ones follow it. */
export async function sentAfterStop(session: string, turn: string) {
  const known = knownSession(session)
  if (known?.server !== 'local' || saysHolder(session) || liveNow(session)?.turn || !paused(session).some((one) => one.turn !== turn)) return
  try {
    await ask(known.server, 'changeQueuedMessage', { session, message: turn, change: { kind: 'sendNow' } })
    goOn(session, turn)
  } catch {
    // It waits with the others, and Resume sends them.
  }
}
