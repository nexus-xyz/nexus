import { platform } from '@/services/platform'

// The preload matches by session. After a quick reopen, only one listener may claim the next port.
const pending = new Map<string, Promise<void>>()

export function connectFilm(session: string, signal: AbortSignal): Promise<MessagePort | null> {
  const before = pending.get(session) ?? Promise.resolve()
  const port = before.then(() => signal.aborted ? null : platform().film(session))
  const done = () => {
    if (pending.get(session) === wait) pending.delete(session)
  }
  const wait = port.then(done, done)
  pending.set(session, wait)
  return port
}
