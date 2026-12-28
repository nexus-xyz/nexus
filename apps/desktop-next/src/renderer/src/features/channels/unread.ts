import type { BoardEvent, BoardMessage } from '@shared/rest/board'

// Which conversations hold messages the person has not seen. The board keeps no read marks, so this computer does: it
// follows the board's events from the last one it handled, and marks a conversation until the person opens it. A port of
// crates/nexus-desktop-channels/src/unread.rs.

export interface Marks {
  /** The last event handled: the next start resumes after it. */
  cursor?: string
  paths: readonly string[]
  /** Those of `paths` with a message that names the person. */
  mentions?: readonly string[]
}

/** Whether a message is addressed to `me`: a direct message, or one that names them. */
export const addressed = (message: BoardMessage, me: string) => message.channel.startsWith('dm/') || message.text.includes(`@[${me}]`)

const unseen = ({ type, message }: BoardEvent, me: string) => (type === 'message.posted' && message && !message.deleted && message.actor !== me ? message : undefined)

/** `me` wrote it, or `open` is on screen: neither is unread. */
export function heard(marks: Marks, events: readonly BoardEvent[], me: string, open: string | undefined): Marks {
  const paths = new Set(marks.paths)
  const mentions = new Set(marks.mentions)
  let cursor = marks.cursor
  for (const event of events) {
    cursor = event.cursor
    const message = unseen(event, me)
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
export function ringing(events: readonly BoardEvent[], me: string, now: number): BoardMessage[] {
  return events.flatMap((event) => {
    const message = unseen(event, me)
    return message && addressed(message, me) && now - Date.parse(message.createdAt) < FRESH ? [message] : []
  })
}
