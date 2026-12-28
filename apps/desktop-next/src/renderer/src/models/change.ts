import { OPERATIONS, type OperationName, type Operations } from '@shared/nexus-kit/protocol/types'
import { core, type CoreServerName, newKey } from '@/services/core'
import { unanswered } from '@/services/unanswered'
import { throughUpdates } from '@shared/engineUpdate'
import { ALLOW_FIRST, CONFIRM_DEVICE, SESSION_STOPPED, STOPPED_WORDS } from '@shared/planLogins'
import { goesWithout } from './account'
import { lookAtPlans } from './cloudPlans'
import { kept } from './kept'
import { isOlder, noteOlder, olderError } from './older'
import { samePerson } from './scope'
import { knownSession } from './sessions/lists'
import { markPersonOnly, markStopped, PERSON_ONLY, PERSON_ONLY_WORDS } from './sessions/personOnly'
import { isProjectPlace } from './workbench/place'

// The one way to call a server's operation, and so to change something there. Each change has a key: the client sends
// it again after a drop, and the server does it once.
//
// When no answer comes, the server may have done it. What makes something new then keeps its key, on this device, until
// the answer is known: the same change asked again is the same change, also from another view, after a reload or a quit.

type Args<Name extends OperationName> = Omit<Operations[Name]['args'], 'idempotencyKey'> & { idempotencyKey?: string }

const KEYED = new Set<string>(OPERATIONS.filter((one) => one.idempotencyKey).map(({ name }) => name))
/** Done twice, these are two things, or an error. The others say how something should be: again does no harm, and the
 *  answer to an old one could be out of date. */
const MAKES = new Set<string>([
  'createSession', 'startCustomAgent', 'startFromSession', 'sendSessionMessage', 'compactSession', 'finishSession', 'rewindSession', 'rewindSessionWithFiles', 'restoreSessionFiles', 'writeSessionFile', 'openSessionPullRequest', 'changePullRequest', 'openTerminal', 'changeSessionWorktree', 'addSchedule', 'runSchedule', 'addNote', 'changeNote',
] satisfies OperationName[])
/** Later than this, the same words are a new wish. */
const SAME = 60 * 60_000
/** What makes nothing new to find twice. Asked again later than this, it is about what is there now, so an hour-old
 *  answer would say "done" and do nothing. */
const SOON = 2 * 60_000
const LASTING = new Set<string>(['createSession', 'startCustomAgent', 'startFromSession', 'sendSessionMessage', 'openSessionPullRequest'] satisfies OperationName[])

/** Changes whose answer is not known, by what they are. A hash stands for the words. */
const asked = kept<{ key: string; at: number; account?: string | null }>('asked', { stays: true })
/** Those under way in this window: one more of the same is meant. */
const underWay = new Set<string>()

/** cyrb53, by bryc (public domain): 53 bits are plenty to tell a person's own changes apart. */
function hash(text: string): string {
  let a = 0xdeadbeef
  let b = 0x41c6ce57
  for (let at = 0; at < text.length; at++) {
    const code = text.charCodeAt(at)
    a = Math.imul(a ^ code, 2654435761)
    b = Math.imul(b ^ code, 1597334677)
  }
  a = Math.imul(a ^ (a >>> 16), 2246822507) ^ Math.imul(b ^ (b >>> 13), 3266489909)
  b = Math.imul(b ^ (b >>> 16), 2246822507) ^ Math.imul(a ^ (a >>> 13), 3266489909)
  return (4294967296 * (2097151 & b) + (a >>> 0)).toString(36)
}

/** The change with this key is over: the same words are a new wish. */
export function forgetKey(key: string) {
  for (const [what, one] of Object.entries(asked.getState())) if (one?.key === key) asked.put(what, undefined)
}

/** A change for the engine on this computer waits while a newer engine takes over, and then goes with the same key. */
const onceUpdated = throughUpdates((then) => {
  let was: string | undefined
  return core('local').statusChanges(({ kind }) => {
    if (kind === 'up' && was && was !== 'up') then()
    was = kind
  })
})

/** How often it is asked again, and for how long. */
const [AGAIN, SIGNS_IN] = [500, 20_000]
/**
 * The engine on this computer does not know yet whose sessions it shows, as right after it started. It says so of every
 * session, also of one that is there, and did nothing of the call: the same call goes again, with its key.
 */
async function onceSignedIn<T>(request: () => Promise<T>): Promise<T> {
  for (const until = Date.now() + SIGNS_IN; ; await new Promise((done) => setTimeout(done, AGAIN))) {
    try {
      return await request()
    } catch (error) {
      if ((error as { code?: string }).code !== 'engine_signed_out' || goesWithout() || Date.now() > until) throw error
    }
  }
}

/** Calls an operation. A caller that keeps a key of its own, such as an unsent message, gives it. `tell` hears what goes, with its key. */
export async function ask<Name extends OperationName>(server: CoreServerName, name: Name, args: Args<Name>, tell?: (sent: Operations[Name]['args']) => void): Promise<Operations[Name]['answer']> {
  const same = samePerson()
  const { session: about, how } = args as { session?: string; how?: string }
  // A merge is one of several ways to finish: the machine may know the others.
  const lacked = how === 'merge' ? `${name}.merge` : name
  if (about && isOlder(about, lacked)) throw olderError()
  const send = async (key?: string, seen = {}) => {
    const sent = key ? { ...args, ...seen, idempotencyKey: key } : args
    tell?.(sent as Operations[Name]['args'])
    // It can wait long for a newer engine, and then goes for nobody else.
    const request = () =>
      onceSignedIn(async () => {
        if (!same()) throw new Error('The account changed.')
        return core(server).request(name, sent as Record<string, unknown>)
      })
    const answer = (await (key && server === 'local' ? onceUpdated(request) : request()).catch((error: Error & { code?: string }) => {
      const { session } = args as { session?: string }
      if (session && noteOlder(session, lacked, error)) throw olderError()
      if (error.code === PERSON_ONLY && session) {
        markPersonOnly(session)
        error.message = PERSON_ONLY_WORDS
      }
      if (error.code === SESSION_STOPPED) {
        if (session) markStopped([session])
        error.message = STOPPED_WORDS
      }
      // The bar over the message box then says how (features/session).
      if (error.code === CONFIRM_DEVICE) {
        lookAtPlans(true)
        error.message = ALLOW_FIRST
      }
      throw error
    })) as Operations[Name]['answer']
    // It is about the sessions of somebody else now: nobody puts its row in this person's list.
    if (!same()) throw new Error('The account changed.')
    return answer
  }
  if (!KEYED.has(name)) return send()
  if (args.idempotencyKey || !MAKES.has(name)) return send(args.idempotencyKey ?? newKey())
  // The account a start names is what the app had read by then, not what the person asked for: an Enter before it is read
  // is the same start. The server takes a key again only with the same call, so a repeat names what the first one did.
  // The notes that go along are no part of it: they can be other ones by then.
  const { account, notes: _, ...wish } = args as { account?: string | null; notes?: unknown }
  const starts = name === 'createSession'
  return keyed([server, name, starts ? wish : args], LASTING.has(name) ? SAME : SOON, send, starts ? { account } : {})
}

/** `send` with a key of its own, or with the one that the same `wish` had when nobody answered. */
async function keyed<T>(wish: [server: string, name: string, args: unknown], within: number, send: (key: string, seen?: { account?: string | null }, again?: boolean) => Promise<T>, first: { account?: string | null }, lost = unanswered): Promise<T> {
  const same = samePerson()
  const [server, name, args] = wish
  const what = `${name}.${hash(JSON.stringify([server, args]))}`
  if (underWay.has(what)) return send(newKey())
  const was = asked.getState()[what]
  const again = was && Date.now() - was.at < within ? was : undefined
  const key = again?.key ?? newKey()
  const seen = again && 'account' in first ? { account: again.account } : first
  asked.put(what, { key, at: Date.now(), ...seen })
  underWay.add(what)
  try {
    const answer = await send(key, seen, !!again)
    asked.put(what, undefined)
    return answer
  } catch (error) {
    // The wait for the answer is no part of the time to ask again.
    if (same()) asked.put(what, lost(error) ? { key, at: Date.now(), ...seen } : undefined)
    throw error
  } finally {
    underWay.delete(what)
  }
}

/** Starts something over REST, once: the same start asked again after no answer is the same one. `again`: this key was sent before, and nobody knows what came of it. */
export const startOnce = <T>(name: string, args: unknown, send: (key: string, again: boolean) => Promise<T>) =>
  keyed(['cloud', name, args], SAME, (key, _, again = false) => send(key, again), {}, (error) => {
    const status = (error as { status?: number }).status
    return status === undefined || status === 0 || status >= 500
  })

/** Calls an operation about a session, on the server that has it. A project's folder before its first session answers some of them too. */
export async function inSession<Name extends OperationName>(session: string, name: Name, args: Omit<Args<Name>, 'session'>): Promise<Operations[Name]['answer']> {
  if (isProjectPlace(session)) return (await import('./workbench/project')).inProject(session, name, args as never)
  const known = knownSession(session)
  if (!known) throw new Error('This session is no longer available.')
  const run = () => ask(known.server, name, { session, ...args } as unknown as Args<Name>)
  return run().catch(async (error: { code?: string }) => {
    if (error.code !== 'host_offline' || !/^(get|list|read|search)Session|^listTerminals$/.test(name)) throw error
    return (await import('./reconnect')).again(session, run, error)
  })
}
