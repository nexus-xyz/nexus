import { wantCursor } from './box'
import { openTool } from './pane'
import { scopedStore } from './scope'
import { sendFirst, startFrom } from './sessions'

// Side chats: questions beside a session.

/** The side chat that the Agents pane shows, by session. */
export const useBeside = scopedStore<{ shown: Record<string, string | undefined> }>(() => ({ shown: {} }))
export const showBeside = (session: string, chat: string | undefined) => useBeside.setState(({ shown }) => ({ shown: { ...shown, [session]: chat } }))

/** A read-only question about a session that does not add to it. */
export async function openSideChat(session: string, question?: string, made?: (chat: string) => void): Promise<boolean> {
  const chat = await startFrom(session, { kind: 'sideChat' })
  if (!chat) return false
  made?.(chat)
  wantCursor(chat)
  showBeside(session, chat)
  openTool(session, 'agents')
  if (question) sendFirst(chat, question)
  return true
}
