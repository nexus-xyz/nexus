import type { BoardEvent, BoardMessage } from '@shared/rest/board'

// Which conversations hold messages the person has not seen. The board keeps no read marks, so this computer does: it
// follows the board's events from the last one it handled, and marks a conversation until the person opens it.

export interface Marks {
  /** The last event handled: the next start resumes after it. */
  cursor?: string
  paths: readonly string[]
  /** Those of `paths` with a message that names the person. */
  mentions?: readonly string[]
}

/** Whether a message is addressed to `me`: a direct message, or one that names them. */
export const addressed = (message: BoardMessage, me: string) => message.channel.startsWith('dm/') || message.text.includes(`@[${me}]`)

export type Mutes = Readonly<Record<string, true | undefined>>
export const muteKey = (channel: string, root?: string) => root ? `thread:${channel}\n${root}` : `channel:${channel}`

function unseen({ type, message }: BoardEvent, me: string, muted: Mutes) {
  if (type !== 'message.posted' || !message || message.deleted || message.actor === me) return
  if (muted[muteKey(message.channel)]) return
  if (message.re && muted[muteKey(message.channel, message.re)] && !message.text.includes(`@[${me}]`)) return
  return message
}

export function markRead(marks: Marks, channel?: string): Marks {
  const keep = (path: string) => !!channel && path !== channel
  return { ...marks, paths: marks.paths.filter(keep), mentions: marks.mentions?.filter(keep) }
}

export const byPriority = (marks: Marks) => {
  const priority = (path: string) => path.startsWith('dm/') || marks.mentions?.includes(path) ? 0 : 1
  return [...marks.paths].sort((a, b) => priority(a) - priority(b))
}

/** `me` wrote it, or `open` is on screen: neither is unread. */
export function heard(marks: Marks, events: readonly BoardEvent[], me: string, open: string | undefined, muted: Mutes = {}): Marks {
  const paths = new Set(marks.paths)
  const mentions = new Set(marks.mentions)
  let cursor = marks.cursor
  for (const event of events) {
    cursor = event.cursor
    const message = unseen(event, me, muted)
    if (!message || message.channel === open) continue
    paths.add(message.channel)
    if (message.text.includes(`@[${me}]`)) mentions.add(message.channel)
  }
  const same = paths.size === marks.paths.length && mentions.size === (marks.mentions?.length ?? 0)
  return { cursor, paths: same ? marks.paths : [...paths], mentions: same ? marks.mentions : mentions.size ? [...mentions] : undefined }
}

/** How old a message can be and still ring: what came while the app was closed is marked unread and no more. */
const FRESH = 2 * 60_000

/** The messages worth a notification. Whether the person is looking at one is for who shows it to say. */
export function ringing(events: readonly BoardEvent[], me: string, now: number, muted: Mutes = {}): BoardMessage[] {
  return events.flatMap((event) => {
    const message = unseen(event, me, muted)
    return message && addressed(message, me) && now - Date.parse(message.createdAt) < FRESH ? [message] : []
  })
}
