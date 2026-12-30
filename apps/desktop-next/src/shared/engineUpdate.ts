import type { CallError } from './nexus-kit/protocol/client/errors'
import type { Holding, LocalUpdate } from './contract'

// The engine's words about its own update, and ours for the person, in one place. An engine with the `engineUpdate`
// feature will say what holds its update in a list of `Holding`. For the ones before it, the list is made by
// src/host/engineUpdate.ts, and partly from the text of a refusal (nexus, lease.rs).

const HELD: readonly [RegExp, Holding['kind']][] = [
  [/waits for your answer/, 'question'],
  [/runs in your shell/, 'terminal'],
  [/an agent is working/, 'turn'],
  [/command runs/, 'command'],
  [/sub-agent runs/, 'subagent'],
  [/wakes up soon/, 'wakeUp'],
  [/waits for a tool/, 'tool'],
  [/sets itself up/, 'setup'],
  [/being installed or updated/, 'agentInstall'],
]
/** What holds an update back, from a refusal such as `busy: This machine is still in use: an agent is working.` */
export function heldBy(refusal: string): Holding[] {
  const kinds = HELD.flatMap(([words, kind]) => (words.test(refusal) ? [{ kind }] : []))
  return kinds.length ? kinds : [{ kind: 'work' }]
}

/** Refused only because the engine makes way for a newer one. Nothing of the call was done or kept, so the same call may go again. */
export const refusedForUpdate = (error: unknown): boolean => {
  const { kind, message } = (error ?? {}) as Partial<CallError>
  return kind === 'refused' && /^(This machine is (updating Nexus|going to sleep)|Nexus is restarting for an update)\b/.test(message ?? '')
}

/** What the update waits for, for the person. Undefined: for nothing. */
export function waitsWords({ waitsFor }: LocalUpdate): string | undefined {
  if (waitsFor.length === 0) return undefined
  const titles = new Map(waitsFor.flatMap(({ session, title }) => (title ? [[session ?? title, title]] : [])))
  if (waitsFor.every(({ elsewhere }) => elsewhere)) {
    if (waitsFor.some(({ kind }) => kind === 'unknown')) return 'Nexus has an update. A terminal may still be open in another organization.'
    return waitsFor.every(({ kind }) => kind === 'terminal') ? 'Nexus updates when your terminals in another organization are closed.' : 'Nexus updates when your work in another organization is done.'
  }
  const many = titles.size > 1 ? `Nexus updates when ${titles.size} sessions are done.` : undefined
  const question = waitsFor.find(({ kind, elsewhere }) => kind === 'question' && !elsewhere)
  if (question) {
    const who = question.title ? `“${question.title}”` : 'A session'
    return `${many ?? 'Nexus is waiting to update.'} ${who} needs your answer.`
  }
  if (many) return many
  if (titles.size === 1) return `Nexus updates when “${[...titles.values()][0]}” is done.`
  return waitsFor.every(({ kind }) => kind === 'terminal') ? 'Nexus updates when your terminals are closed.' : 'Nexus updates when the running work is done.'
}
/** What the press does, said before it. */
export const UPDATE_NOW = 'Updating now closes your open terminals in every organization, and stops what runs in them and the work of your agents.'

/** The engine opens again by itself when no update comes (2 minutes). */
const LOOK_MS = 2_000
const LIMIT_MS = 150_000

/**
 * Sends changes through an engine's update. One that comes while the engine makes way is refused. It waits here for the
 * new engine and goes again with its key, and the ones after it wait behind it, so they arrive in their order.
 * `up`: calls back once when a new connection is there, and answers how to stop waiting for it.
 */
export function throughUpdates(up: (then: () => void) => () => void, look = LOOK_MS, limit = LIMIT_MS) {
  let shut: Promise<void> | undefined
  const opens = () =>
    (shut ??= new Promise<void>((done) => {
      const over = () => {
        clearTimeout(timer)
        stop()
        shut = undefined
        done()
      }
      const timer = setTimeout(over, look)
      const stop = up(over)
    }))
  return async <T>(send: () => Promise<T>): Promise<T> => {
    const until = Date.now() + limit
    while (shut) await shut
    for (;;) {
      try {
        return await send()
      } catch (error) {
        if (!refusedForUpdate(error) || Date.now() > until) throw error
        await opens()
      }
    }
  }
}
