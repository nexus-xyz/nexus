// A move to a new worktree and a fork's copy of the history. The engine's fake refuses the move and forks a session
// with no history, so this does what the engine of a computer does (nexus-workbench `moving.rs` and `fork_thread`):
// the same refusals, the worktree on the session's row, the copied events and the notice.

import type { Ask } from './rewind'

interface Answer {
  ok?: object
  error?: unknown
}
interface Worktree {
  path: string
  branch: string
  base: string
  removed?: boolean
}
interface Row {
  id: string
  title: string
  project?: string | null
  busy?: boolean
  createdAt: string
  details?: { status?: string; source?: string; sideChat?: boolean; worktree?: Worktree | null }
}
interface Stored {
  seq: number
  at: string
  event: { kind: string; before?: number; turn?: number }
}
type Emit = (session: string, event: object) => Promise<void>

const refused = (message: string): Answer => ({ error: { type: 'invalid_request_error', code: 'invalid_request', message } })
const busy = (row: Row) => row.busy === true || row.details?.status === 'running' || row.details?.status === 'waiting'
const slug = (title: string) => title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 40) || 'session'

export class Branching {
  /** What the server cannot keep on a row, by session. */
  readonly #rows = new Map<string, { title?: string; createdAt?: string; source?: string; worktree?: Worktree }>()
  readonly #moves = new Set<string>()

  /** A frame of the server, with the rows as an engine would send them. */
  onto(frame: string): string {
    if (![...this.#rows.keys()].some((id) => frame.includes(`"${id}"`))) return frame
    return JSON.stringify(
      JSON.parse(frame, (_key, value: unknown) => {
        const row = value as Partial<Row> | null
        const set = typeof row?.id === 'string' && typeof row.createdAt === 'string' ? this.#rows.get(row.id) : undefined
        if (!set) return value
        const { title, createdAt, source, worktree } = set
        return { ...row, ...(title && { title }), ...(createdAt && { createdAt }), details: { status: 'idle', provider: 'subscription:claude:own', costUsd: 0, ...row!.details, ...(source && { source }), ...(worktree && { worktree }) } }
      }),
    )
  }

  async move(args: Record<string, unknown>, ask: Ask, emit: Emit): Promise<Answer> {
    const { session, idempotencyKey } = args
    if (typeof session !== 'string' || typeof idempotencyKey !== 'string' || !idempotencyKey) return refused('changeSessionWorktree needs session, change and idempotencyKey.')
    const answer = async () => {
      const found = await ask('getSession', { session })
      return found.error ? found : { ok: { row: (found.ok as { row: Row }).row } }
    }
    if (this.#moves.has(idempotencyKey)) return answer()
    const rows = await this.#list(ask)
    const row = rows.find((one) => one.id === session)
    if (!row) return refused('That session is not there.')
    if (busy(row)) return refused('The agent, its sub-agents or its commands are still working. Stop them or wait for them to finish, then move the session.')
    if (row.details?.sideChat) return refused("A side chat works in its session's folder. Move the session instead.")
    if (row.details?.worktree) return refused('This session already works in a worktree of its own.')
    if (rows.some((one) => one.id !== session && one.project === row.project && !one.details?.worktree && busy(one))) return refused("Another session's agent is working in the project's folder. Wait for its turn to end.")
    const worktree = { path: `~/.nexus/worktrees/${slug(row.title)}`, branch: `nexus/${slug(row.title)}`, base: 'main' }
    this.#moves.add(idempotencyKey)
    this.#rows.set(session, { ...this.#rows.get(session), worktree })
    await emit(session, { kind: 'notice', text: `Moved to a new worktree at ${worktree.path}, on branch ${worktree.branch}. The uncommitted changes came with it, and the agent goes on there at the next message. The project's folder is clean.` })
    return answer()
  }

  /** The worktree goes off the disk, and the engine refuses it when work would be lost. In a world: a changed file. */
  async remove(args: Record<string, unknown>, ask: Ask, emit: Emit): Promise<Answer> {
    const { session, idempotencyKey } = args
    if (typeof session !== 'string' || typeof idempotencyKey !== 'string' || !idempotencyKey) return refused('changeSessionWorktree needs session, change and idempotencyKey.')
    const row = (await this.#list(ask)).find((one) => one.id === session)
    const worktree = row?.details?.worktree
    if (!row || !worktree) return refused('This session has no worktree of its own.')
    if (busy(row)) return refused('The agent is still working. Stop it first.')
    if (/uncommitted/.test(row.title)) return refused('It has changes that are not committed.')
    if (!worktree.removed) {
      this.#rows.set(session, { ...this.#rows.get(session), worktree: { ...worktree, removed: true } })
      await emit(session, { kind: 'notice', text: `Removed the worktree. The branch ${worktree.branch} is kept.` })
    }
    const found = await ask('getSession', { session })
    return found.error ? found : { ok: { row: { ...(found.ok as { row: Row }).row, details: { ...row.details, worktree: { ...worktree, removed: true } } } } }
  }

  async fork(args: Record<string, unknown>, ask: Ask, emit: Emit): Promise<Answer> {
    const session = String(args.session)
    const { after } = args.start as { after?: number }
    const source = (await this.#list(ask)).find((one) => one.id === session)
    if (source?.details?.sideChat) return refused("A side chat can't be forked. Bring its answer back to its session instead.")
    const events = await this.#events(ask, session)
    const gone = events.flatMap(({ seq, event }) => (event.kind === 'rewind' ? [[event.before! - 1, seq]] : event.kind === 'revert' ? [[event.turn!, seq]] : []))
    const kept = events.filter(({ seq, event }) => event.kind !== 'rewind' && event.kind !== 'revert' && !gone.some(([from, end]) => from! < seq && seq < end!))
    const ends = kept.filter(({ event }) => event.kind === 'turnEnd')
    const at = after === undefined ? ends.at(-1) : ends.find(({ seq }) => seq === after)
    if (!at) return refused(after === undefined ? 'This session has no recorded files to fork from yet.' : "That turn's files weren't recorded, so it can't be forked.")
    const made = await ask('startFromSession', args)
    if (made.error || !source) return made
    const { id, createdAt } = (made.ok as { row: Row }).row
    // The same call again answers the same session: it has its history already.
    if (this.#rows.has(id)) return made
    const title = `Fork of ${source.title}`
    this.#rows.set(id, { title, source: session, worktree: { path: `~/.nexus/worktrees/${slug(title)}`, branch: `nexus/${slug(title)}`, base: source.details?.worktree?.base ?? 'main' } })
    const copied = kept.filter(({ seq }) => seq <= at.seq)
    for (const { event } of copied) await emit(id, event)
    // The copies have the time of the copy, and an engine keeps the first ones. The fork counts as made after them, so
    // none of them is taken for its own answer.
    const last = (await this.#events(ask, id)).at(-1)
    this.#rows.set(id, { ...this.#rows.get(id), createdAt: new Date(Date.parse(last?.at ?? createdAt) + 1).toISOString() })
    const turns = copied.filter(({ event }) => event.kind === 'turnEnd').length
    await emit(id, { kind: 'notice', text: `Forked from "${source.title}" after ${turns} ${turns === 1 ? 'turn' : 'turns'}. The files are as they were then, in a worktree of its own.` })
    const found = await ask('getSession', { session: id })
    return found.error ? made : { ok: { row: (found.ok as { row: Row }).row } }
  }

  async #list(ask: Ask): Promise<Row[]> {
    return ((await ask('listSessions', { details: true, limit: 200 })).ok as { rows?: Row[] } | undefined)?.rows ?? []
  }

  async #events(ask: Ask, session: string): Promise<Stored[]> {
    const events: Stored[] = []
    for (let head = 1, after = 0; after < head; ) {
      const got = (await ask('listSessionEvents', { session, after })).ok as { events: Stored[]; head: number } | undefined
      if (!got?.events.length) break
      events.push(...got.events)
      after = got.events.at(-1)!.seq
      head = got.head
    }
    return events
  }
}
