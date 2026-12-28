import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { statusOf } from '@shared/view-models/attention'

/** What a session is doing, as far as a notification goes. */
export type Told = 'approval' | 'error' | 'running' | 'idle'
export const toldOf = (row: SessionRow): Told => {
  const status = statusOf(row)
  return status === 'starting' ? 'running' : (status as Told)
}

const WORDS: Partial<Record<Told, string>> = { approval: 'Needs your answer', error: 'Stopped with an error', idle: 'Finished' }

/** What to say of a session that went from one to the other. Undefined: nothing. */
export function moment(was: Told | undefined, is: Told): string | undefined {
  // A session that is new here tells nothing of its own past. One that rests ended before.
  if (was === undefined || was === is) return undefined
  return is === 'approval' || was === 'running' ? WORDS[is] : undefined
}
