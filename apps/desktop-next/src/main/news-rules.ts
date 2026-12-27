import type { News, SessionNews } from '@shared/news'
import { momentsBetween, type Moment } from './notify-rules'

// What changed between two lists of sessions. Each server is judged alone, and only while its whole list is here: the
// engine of this computer starts again while the cloud's list stays.

type Server = SessionNews['server']

/** Finds the sessions that were deleted, here or on another device. */
export class Deleted {
  #before = new Map<string, Server>()

  read({ loaded, sessions }: News): string[] {
    const now = new Map(sessions.map(({ id, server }) => [id, server]))
    const gone: string[] = []
    for (const [id, server] of this.#before) {
      if (now.has(id)) continue
      if (loaded[server]) gone.push(id)
      else now.set(id, server)
    }
    this.#before = now
    return gone
  }
}

/** Finds what a person should hear of. */
export class Moments {
  #before = new Map<string, SessionNews>()
  #since = new Map<string, number>()
  /** The servers whose list was here once. What the first one holds is not news. */
  #known = new Set<Server>()
  /** Sessions of a first list whose requests are not read yet: those were there before too. */
  #quiet = new Set<string>()
  #person: string | null = null

  /** Another person: the cloud's list and that of their own agent start over. This computer's sessions are the same ones. */
  #turnTo(person: string | null) {
    if (person === this.#person) return
    this.#person = person
    this.#known.delete('cloud')
    this.#known.delete('nexus')
    for (const [id, { server }] of this.#before) if (server !== 'local') this.#before.delete(id)
  }

  read({ loaded, sessions }: News, person: string | null, now: number): Moment[] {
    this.#turnTo(person)
    const next = new Map<string, SessionNews>()
    // Its server is away: the session waits as it was. Its work ended with the connection, so its end is not told.
    for (const [id, was] of this.#before) if (!loaded[was.server]) next.set(id, { ...was, busy: false })
    const judged: SessionNews[] = []
    for (const session of sessions) {
      const { id, server, settling, prompts } = session
      if (!loaded[server]) continue
      const first = !this.#known.has(server)
      const was = this.#before.get(id)
      if (first && settling) this.#quiet.add(id)
      // Until its requests are read, the ones it had still count as told.
      next.set(id, settling ? { ...session, prompts: [...(was?.prompts ?? []), ...prompts] } : session)
      if (first) continue
      if (this.#quiet.has(id) && !settling) {
        this.#quiet.delete(id)
        this.#before.set(id, { ...(was ?? session), prompts })
      }
      judged.push(session)
    }
    for (const server of ['local', 'cloud', 'nexus'] as const) if (loaded[server]) this.#known.add(server)
    const moments = momentsBetween(this.#before, judged, this.#since, now)
    for (const id of this.#since.keys()) if (!next.get(id)?.busy) this.#since.delete(id)
    for (const { id, busy } of next.values()) if (busy && !this.#since.has(id)) this.#since.set(id, now)
    this.#before = next
    return moments
  }

  /** Whether the request still waits, as far as is known. */
  waits = (session: string, prompt: string) => !!this.#before.get(session)?.prompts.some(({ id }) => id === prompt)
}
