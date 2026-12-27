import type { Client } from '@shared/nexus-kit/protocol/client'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'

// Which agents work, asked of the engine when the person quits: the watched list is a moment behind.
//
// Between two turns the engine says for up to half a second that a session does nothing, while the next message is on its
// way to the agent. So a session that did something just now counts as `near`: the count looks at it again, and a stop
// goes to it too. The engine keeps such a message when it is stopped, so one stop for each session is enough.

const NEAR_MS = 2000
/** Nothing worked for this long: it is over. */
const QUIET_MS = 1000
const LOOK_MS = 100

const wait = () => new Promise((done) => setTimeout(done, LOOK_MS))

export type Row = Pick<SessionRow, 'id' | 'busy' | 'parent' | 'updatedAt'>
export type Look = () => Promise<readonly Row[]>

export const lookAt = (client: Client): Look => async () => {
  const all: Row[] = []
  let cursor: string | null | undefined
  do {
    const { rows, next } = await client.call('listSessions', cursor ? { cursor } : {})
    all.push(...rows)
    cursor = next
  } while (cursor)
  return all
}
/** At work, or between two turns. */
export const near = (row: Row) => row.busy || Date.now() - Date.parse(row.updatedAt) < NEAR_MS

/** How many work, without those that another one started. */
export async function countAtWork(look: Look): Promise<number> {
  const begun = Date.now()
  for (;;) {
    const rows = (await look()).filter((row) => !row.parent)
    const busy = rows.filter((row) => row.busy).length
    if (busy || !rows.some(near) || Date.now() - begun >= QUIET_MS) return busy
    await wait()
  }
}
