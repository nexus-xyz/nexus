import type { Client, WatchItem, SessionPush } from './nexus-kit/protocol/client'
import { newIdempotencyKey } from './nexus-kit/idempotency-key'
import type { QueuedMessage } from './nexus-kit/protocol/types'

// Every Stop of a turn on this computer goes through here: the button, the Browser's bar, quitting and a restart of the
// agent. After a Stop the messages that wait stay until the person goes on. A newer engine does that by itself (nexus
// #2845); an older one, such as 0.15.3-beta.6, sends them once the turn is over, and nothing in its hello tells the two
// apart. So each waiting message is held first: the older engine then starts none.
//
// An engine that says `pullRequestWatch` (nexus #2930) is newer than that rule, and nothing is held for it. It keeps each
// hold as the person's own (nexus #3014), so what we held would stay behind when they go on with a new message.

/** How long a read of the queue may take. Stop is pressed to stop. */
const READ_MS = 1500

/** The messages that wait, asked of the server itself: a session that is not open has them too. */
export async function queueOf(client: Client, session: string): Promise<readonly QueuedMessage[]> {
  const { head } = await client.call('listSessionEvents', { session, after: 0, limit: 1 })
  return new Promise((resolve, reject) => {
    const over = (end: () => void) => {
      clearTimeout(timer)
      watch.end()
      end()
    }
    const timer = setTimeout(() => over(() => reject(new Error("The queue didn't come."))), READ_MS)
    const watch = client.watchSession(session, head, (item: WatchItem<SessionPush>) => {
      if (item.kind === 'ended') over(() => reject(new Error(item.error.message)))
      else if (item.kind === 'push' && item.push.event === 'sessionLive') {
        const { queue } = item.push.payload
        over(() => resolve(queue ?? []))
      }
    })
  })
}

/**
 * Holds what waits, then does `stop`. False: a message could not be held, so the agent may still send it. `stop` runs
 * whatever happens.
 */
export async function keepThenStop(client: Client, session: string, stop: () => Promise<unknown>): Promise<boolean> {
  if (client.hello()?.features?.includes('pullRequestWatch')) return stop().then(() => true)
  const hold = async () => {
    const open = (await queueOf(client, session)).filter((one) => !one.held)
    const failed = await Promise.all(
      open.map(({ turn }) => client.call('changeQueuedMessage', { session, message: turn, change: { kind: 'hold', held: true }, idempotencyKey: newIdempotencyKey() }).then(() => false, () => true)),
    )
    // One that left the queue by itself is nothing to hold.
    if (!failed.some(Boolean)) return true
    const left = await queueOf(client, session)
    return !open.some(({ turn }, at) => failed[at] && left.some((one) => one.turn === turn))
  }
  const held = await hold().catch(() => false)
  await stop()
  return held
}

export const interrupt = (client: Client, session: string) => () => client.call('interruptSession', { session, idempotencyKey: newIdempotencyKey() })
