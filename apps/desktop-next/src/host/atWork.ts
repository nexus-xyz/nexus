import type { Client } from '@shared/nexus-kit/protocol/client'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'

// Which agents work, asked of the engine when the person quits: the watched list is a moment behind.
//
// Between two turns the engine says for up to half a second that a session does nothing, while the next message is on its
// way to the agent. So a session that did something just now counts as `near`, and is looked at again.
// The engine answers a stop at once, and that message can still start a turn after it. That one is stopped too, and what
// waits stays kept.
//
// TODO: once the pinned engine keeps such a message itself when it is stopped (nexus-workbench, `Workbench::keep_line`),
// the first stop is enough and `stopAll` goes away.

const NEAR_MS = 2000
/** Nothing worked for this long: it is over. */
const QUIET_MS = 1000
/** An agent that got a stop has this long to end before it gets another. */
const AGAIN_MS = 500
const LOOK_MS = 100
/** Below the time that main waits (`stopAgents` in src/main/news.ts). */
const LIMIT_MS = 4500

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
const near = (row: Row) => row.busy || Date.now() - Date.parse(row.updatedAt) < NEAR_MS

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

/**
 * Stops the sessions that work at the first look. What else starts meanwhile was not part of the question. Answers how
 * many they are, how many stops it sent, and how many still work.
 */
export async function stopAll(look: Look, stop: (session: string) => Promise<unknown>) {
  const sentAt = new Map((await look()).filter(near).map(({ id }) => [id, -Infinity]))
  const begun = Date.now()
  let busyAt = begun
  let sent = 0
  let left = 0
  while (sentAt.size) {
    const busy = (await look()).filter((row) => row.busy && sentAt.has(row.id)).map(({ id }) => id)
    const now = Date.now()
    left = busy.length
    if (left) busyAt = now
    if (now - busyAt >= QUIET_MS || now - begun >= LIMIT_MS) break
    const due = busy.filter((id) => now - sentAt.get(id)! >= AGAIN_MS)
    for (const id of due) sentAt.set(id, now)
    sent += due.length
    await Promise.all(due.map((id) => stop(id)))
    await wait()
  }
  return { sessions: sentAt.size, sent, left }
}
