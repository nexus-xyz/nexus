import { core } from '@/services/core'
import { samePerson } from '../scope'
import { takeRow } from './lists'
import { hasEnded } from './over'
import { left, of, put } from './waited'

// What became of the messages that left a cloud session's queue (./waited.ts).

/** One that starts leaves the queue a moment before its turn is told. */
const A_MOMENT = 3_000
/** Before the same is asked again, when the server could not say. */
const LATER = 60_000
const TRIES = 5
const looking = new Set<string>()

/** Asks about those that left the queue, and again for what leaves it meanwhile. */
export function check(session: string, tries = TRIES) {
  if (tries === 0 || looking.has(session) || left(session).length === 0) return
  looking.add(session)
  const again = (sure: boolean) => (looking.delete(session), check(session, sure ? TRIES : tries - 1))
  setTimeout(() => void look(session).then((sure) => (sure ? again(true) : setTimeout(again, LATER, false))), A_MOMENT)
}

/** Before the same is asked again for a person who looks at the end of it. */
const SOON = 5_000
/** For a session that ended, with somebody there: asks about `turns` at once, and until the server has said it of each. */
export async function settle(session: string, turns: readonly string[], signal: AbortSignal) {
  while (!signal.aborted && !(await look(session, turns))) await new Promise((go) => setTimeout(go, SOON))
}

/** What became of `turns`: those that left the queue. Answers whether the server said it of each. */
async function look(session: string, turns: readonly string[] = left(session).map(({ turn }) => turn)): Promise<boolean> {
  const same = samePerson()
  const fates = await Promise.all(turns.map(async (turn) => [turn, await fate(session, turn)] as const))
  // One that never ran was taken away on another device, unless its session ended.
  const row = fates.some(([, how]) => how === 'never' || how === 'waits') ? await core('cloud').call('getSession', { session }).then(({ row }) => row, () => undefined) : undefined
  if (!same()) return true
  const over = !!row && hasEnded('cloud', row.state)
  if (over) takeRow('cloud', row)
  const now = new Map(fates)
  put(session, of(session).flatMap((one) => {
    const how = now.get(one.turn)
    if (how === 'ran') return []
    if (how === 'refused') return [{ ...one, never: true as const }]
    // What still waits in one that ended never runs either.
    if (over && (how === 'never' || how === 'waits')) return [{ ...one, never: true as const }]
    return how === 'never' && row ? [] : [one]
  }))
  return fates.every(([, how]) => how === 'ran' || how === 'refused' || (how === 'never' && !!row) || (how === 'waits' && over))
}

async function fate(session: string, turn: string): Promise<'ran' | 'never' | 'refused' | 'waits' | 'open'> {
  try {
    const { state, startedAt } = await core('cloud').call('getTurn', { session, turn })
    if (startedAt || state === 'done') return 'ran'
    return state === 'interrupted' ? 'never' : state === 'failed' ? 'refused' : 'waits'
  } catch (error) {
    return (error as { code?: string }).code === 'turn_not_found' ? 'never' : 'open'
  }
}
