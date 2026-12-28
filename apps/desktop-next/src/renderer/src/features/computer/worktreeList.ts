import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { inSession } from '@/models/change'
import { isBorrowed } from '@/models/sessions/actions'
import { knownSession, takeRow } from '@/models/sessions/lists'
import { sayError } from '@/models/workbench/server'

/** Idle for this long, a worktree counts as unused: the days that the cleanup starts with. */
const IDLE_DAYS = 14
const DAY = 24 * 60 * 60_000

export interface Worktree {
  /** The session to ask about it, and whose title it shows. */
  session: string
  title: string
  project: string
  branch: string
  /** Why nobody seems to need it. Absent: it is in use. */
  unused?: string
  live: boolean
  at: number
}

const isLive = (row: SessionRow) => row.busy || !!row.background || ['starting', 'running', 'waiting'].includes(row.details?.status ?? '')

/**
 * The worktrees that sessions still have on the disk, unused ones first, the oldest of them first. Sessions that share
 * one are one line: it is unused only when it is for all of them. The engine tells of no worktree without a session
 *.
 */
export function worktreesOf(rows: readonly SessionRow[], now: number): Worktree[] {
  const found = new Map<string, SessionRow[]>()
  for (const row of rows) {
    const { worktree } = row.details ?? {}
    // A folder of the installed app is not this one's to remove.
    if (!worktree || worktree.removed || isBorrowed(row)) continue
    const key = JSON.stringify([row.project, worktree.branch])
    found.set(key, [...(found.get(key) ?? []), row])
  }
  const all = [...found.values()].map((sharing): Worktree => {
    const at = (row: SessionRow) => Date.parse(row.updatedAt)
    const kept = sharing.filter((row) => !row.archived)
    const row = (kept.length ? kept : sharing).reduce((a, b) => (at(b) > at(a) ? b : a))
    const live = sharing.some(isLive)
    const days = Math.floor((now - at(row)) / DAY)
    const unused = live ? undefined : kept.length === 0 ? 'Session archived' : days >= IDLE_DAYS ? `Not used for ${days} days` : undefined
    return { session: row.id, title: row.title, project: row.project ?? '', branch: row.details!.worktree!.branch, live, at: at(row), ...(unused && { unused }) }
  })
  return all.sort((a, b) => Number(!a.unused) - Number(!b.unused) || (a.unused ? a.at - b.at : b.at - a.at))
}

/** Removes them one after the other. The computer keeps one whose work would be lost, and says why: by session. */
export async function removeWorktrees(sessions: readonly string[]): Promise<Record<string, string>> {
  const kept: Record<string, string> = {}
  for (const session of sessions) {
    try {
      const { row } = await inSession(session, 'changeSessionWorktree', { change: 'remove' })
      const server = knownSession(session)?.server
      if (server) takeRow(server, row)
    } catch (refused) {
      kept[session] = sayError(refused)
    }
  }
  return kept
}
