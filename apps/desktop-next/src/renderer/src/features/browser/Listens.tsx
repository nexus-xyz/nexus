import { useWeb } from '@/models/web'

/**
 * Keeps the session's Browser up to date while the session is on screen, also with the pane closed. Main tells only a
 * window that listens: the agent opened a page, or a Browser in a window of its own came back.
 */
export function Listens({ session }: { session: string }) {
  useWeb(session)
  return null
}
