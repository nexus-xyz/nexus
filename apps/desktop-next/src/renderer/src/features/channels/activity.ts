import type { BoardMessage, BoardThread } from '@shared/rest/board'
import { kept } from '@/models/kept'
import { scopedStore } from '@/models/scope'
import { muteKey } from './unread'

export type Inbox = 'unread' | 'threads' | 'drafts'
export const useMuted = kept<true>('channel-mutes')
export function toggleMute(channel: string, root?: string) {
  const key = muteKey(channel, root)
  useMuted.put(key, useMuted.getState()[key] ? undefined : true)
}

interface Recent {
  channel: string
  root: string
  last: BoardMessage
  thread: boolean
}

// Keep previews in memory only. Learn about activity from the open views and the event
// stream, without fetching a full history for every channel and direct message.
export const useRecent = scopedStore<{ entries: Recent[] }>(() => ({ entries: [] }))

export function remember(messages: readonly BoardMessage[], visited = false) {
  if (!messages.length) return
  const entries = new Map(useRecent.getState().entries.map((entry) => [entry.root, entry]))
  for (const message of messages) {
    const root = message.re ?? message.id
    const before = entries.get(root)
    if (message.deleted) {
      if (message.id === root || message.id === before?.last.id) entries.delete(root)
      continue
    }
    const thread = visited || !!message.re || !!before?.thread
    const older = before && (before.last.createdAt > message.createdAt || (before.last.id === message.id && before.last.revision > message.revision))
    entries.set(root, { channel: message.channel, root, thread, last: older ? before.last : message })
  }
  useRecent.setState({ entries: [...entries.values()].sort((a, b) => b.last.createdAt.localeCompare(a.last.createdAt)).slice(0, 200) })
}

export function rememberRoots(roots: readonly BoardThread[]) {
  remember(roots.map(({ message, last }) => message.deleted ? message : last ?? message))
}
