import type { FilmPlace } from '@shared/ipc'
import { tell } from '../host'

// Which folder a session works in, and whether the person trusts it. The engine says so, by way of the host: a window
// or an agent only ever names a session.

const LONGEST = 10_000
let last = 0
const waiting = new Map<number, (place: FilmPlace | null) => void>()

/** Null: the session is not on this computer, or nobody can say. */
export function placeOf(session: string, signal?: AbortSignal): Promise<FilmPlace | null> {
  if (signal?.aborted) return Promise.resolve(null)
  const id = ++last
  return new Promise((resolve) => {
    const cancel = () => takePlace(id, null)
    const timer = setTimeout(cancel, LONGEST)
    signal?.addEventListener('abort', cancel, { once: true })
    waiting.set(id, (place) => {
      clearTimeout(timer)
      signal?.removeEventListener('abort', cancel)
      resolve(place)
    })
    tell({ kind: 'film-place', id, session })
  })
}
export function takePlace(id: number, place: FilmPlace | null) {
  waiting.get(id)?.(place)
  waiting.delete(id)
}
