import { kept } from '@/models/kept'

// Which comments went to Nexus. By itself, because each open session looks here, and the rest loads only when it is needed.

export interface Asked {
  /** The session that made the page. The side chats are beside it, and a change goes to it. */
  session: string
  page: string
  thread: string
  chat?: string
  /** The answer came. */
  done?: true
  /** The change went to the session. Once for each comment. */
  change?: true
  failed?: true
}
export const useAsked = kept<Asked>('page-comments', { session: (_, { session }) => session })
