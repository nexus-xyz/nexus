// `finishSession` for a subsession: merge, keep this one, discard. The engine's fake only takes the sessions it
// started itself, and a real computer takes any that has a parent (nexus-workbench `linked/merge.rs`), with these
// refusals. It reads the sessions from the server, so it also knows those of a world. Closing a side chat and sending
// a fork back stay with the server.

import type { Ask } from './rewind'

interface Answer {
  ok?: object
  error?: unknown
}
interface Row {
  id: string
  title: string
  parent?: string | null
  busy?: boolean
  archived: boolean
  details?: {
    status?: string
    group?: string | null
    crossProject?: boolean
    review?: unknown
    worktree?: { branch: string; removed?: boolean; changes?: { files: number } | null } | null
  }
}

const refused = (message: string): Answer => ({ error: { type: 'invalid_request_error', code: 'invalid_request', message } })
// `state` says the agent is loaded. In a turn, or waiting on the person, is `busy` and its status.
const busy = (row: Row) => row.busy === true || row.details?.status === 'running' || row.details?.status === 'waiting'

export const FINISHES = ['merge', 'keep', 'discard']

export async function finish(args: Record<string, unknown>, ask: Ask, emit: (session: string, event: object) => Promise<void>): Promise<Answer> {
  const { session, how, idempotencyKey } = args
  if (typeof session !== 'string' || typeof idempotencyKey !== 'string' || !idempotencyKey) return refused('finishSession needs session, how and idempotencyKey.')
  // A row says its worktree and group only where the listing is asked for details.
  const rows = ((await ask('listSessions', { details: true, limit: 200 })).ok as { rows?: Row[] } | undefined)?.rows ?? []
  const child = rows.find((row) => row.id === session)
  if (!child) return refused('That session is not there.')
  if (!child.parent) return refused('This session is not a subsession.')
  const archive = async (id: string) => void (await ask('updateSession', { session: id, archived: true, idempotencyKey: `${idempotencyKey}:${id}` }))
  if (how === 'discard') {
    // The ones it started stop with it.
    await ask('interruptSession', { session, idempotencyKey: `${idempotencyKey}:stop` })
    if (!child.archived) await archive(session)
    return { ok: { discarded: [session] } }
  }
  const details = child.details ?? {}
  if (details.crossProject) return refused("This subsession works in another project: its branch is not in its parent's repository.")
  if (!details.worktree) return refused("This subsession has no branch of its own to merge: it works in its project's folder.")
  if (details.review) return refused('This subsession reviews a pull request: it has no branch of its own to merge.')
  if (busy(child)) return refused(`"${child.title}" is still working. Wait for its turn to end, or stop it, then merge.`)
  const parent = rows.find((row) => row.id === child.parent)
  if (parent && busy(parent)) return refused("The parent's agent is in a turn. Merge once its turn ends, or stop it first.")
  if (parent?.details?.worktree?.removed) return refused("The parent's worktree was removed: there is no folder to merge into.")
  const branch = details.worktree.branch
  const into = parent?.details?.worktree?.branch ?? 'main'
  const merge = details.worktree.changes?.files ? { kind: 'merged', branch, into, commit: '8c1f0d2a9b7e4f31c6a5d8e2b0f4719a3c5e6d21' } : { kind: 'upToDate', branch, into }
  if (merge.kind === 'merged') await emit(child.parent, { kind: 'notice', text: `Merged subsession "${child.title}" (${branch}) into ${into}.` })
  if (how !== 'keep') return { ok: { merge } }
  // The other attempts at the same task: the same parent and group. The first message is the task.
  const task = async (id: string) => {
    const page = (await ask('listSessionEvents', { session: id, after: 0 })).ok as { events?: { event: { kind: string; text?: string } }[] } | undefined
    return page?.events?.find((one) => one.event.kind === 'user')?.event.text?.trim()
  }
  const own = details.group ? await task(session) : undefined
  const discarded: string[] = []
  if (own !== undefined) {
    for (const other of rows) {
      if (other.id === session || other.archived || other.parent !== child.parent || other.details?.group !== details.group || (await task(other.id)) !== own) continue
      await ask('interruptSession', { session: other.id, idempotencyKey: `${idempotencyKey}:stop:${other.id}` })
      await archive(other.id)
      discarded.push(other.id)
    }
  }
  return { ok: { merge, discarded } }
}
