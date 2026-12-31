// Which sessions "@" offers, in which order. The same as Nexus GPUI's picker: what starts with the words first, then
// what has a word that starts with them, then what holds them anywhere; the newest first within each.

import type { DirectorySession, SessionRow } from '@shared/nexus-kit/protocol/types'
import { millis } from '@shared/view-models'
import { age } from '@/lib/format'
import { useArrangement, useLists } from '@/models/sessions'
import { readDirectory, useDirectory } from '@/models/sessions/directory'
import { now } from '@/services/core'
import { sessionMention } from '@/lib/mentionTokens'
import { directoryTone, directoryWhere, standing } from '@/features/mentions'
import type { Suggestion } from './sources'

/** Shown for words typed. */
export const SESSIONS_MATCHED = 5
/** Shown before any word: the latest. */
export const SESSIONS_LATEST = 3

/** Where the words are in a name. `tier` 0: at its start, 1: at a word's start, 2: anywhere. */
export interface Match {
  tier: 0 | 1 | 2
  from: number
  to: number
}

export function matchIn(text: string, query: string): Match | undefined {
  const lower = text.toLowerCase()
  const q = query.toLowerCase()
  if (!q) return { tier: 0, from: 0, to: 0 }
  if (lower.startsWith(q)) return { tier: 0, from: 0, to: q.length }
  for (const word of lower.matchAll(/[^\s._-]+/g)) if (word.index > 0 && lower.startsWith(q, word.index)) return { tier: 1, from: word.index, to: word.index + q.length }
  const at = lower.indexOf(q)
  return at < 0 ? undefined : { tier: 2, from: at, to: at + q.length }
}

/** What a session to name needs: a row of the lists, or a session of the directory (which has no time). */
type Nameable = Pick<SessionRow, 'id' | 'title'> & { name?: string | null; archived?: boolean; updatedAt?: string }

export interface Found<Row extends Nameable = SessionRow> {
  row: Row
  /** In the title, or undefined when only its own name matched. */
  match?: Match
}

/** The sessions to offer for `query`. Never the session the message goes to, a side chat or an archived one. One with
 *  no time comes after the others of its tier, in the order given. */
export function matchSessions<Row extends Nameable>(rows: Iterable<Row>, query: string, { own, sideChats }: { own?: string; sideChats: { has(id: string): boolean } }): Found<Row>[] {
  const q = query.trim()
  const found: (Found<Row> & { tier: number; at: number })[] = []
  for (const row of rows) {
    if (row.id === own || row.archived || sideChats.has(row.id)) continue
    const inTitle = matchIn(titleOf(row), q)
    const inName = row.name ? matchIn(row.name, q) : undefined
    const tier = Math.min(inTitle?.tier ?? 3, inName?.tier ?? 3)
    if (tier > 2) continue
    found.push({ row, match: inTitle && q ? inTitle : undefined, tier, at: row.updatedAt ? millis(row.updatedAt) : 0 })
  }
  found.sort((a, b) => (q ? a.tier - b.tier : 0) || b.at - a.at)
  return found.slice(0, q ? SESSIONS_MATCHED : SESSIONS_LATEST).map(({ row, match }) => ({ row, match }))
}

/** The sessions of the directory that the lists do not have already. */
export const elsewhere = (directory: Iterable<DirectorySession>, listed: { has(id: string): boolean }) => [...directory].filter(({ id }) => !listed.has(id))

const titleOf = (row: Pick<SessionRow, 'title'>) => row.title.trim() || 'New session'

/** Reads the person's sessions on other computers again as the menu opens, and says when they come. */
export function watchDirectory(changed: () => void) {
  readDirectory()
  return useDirectory.subscribe(changed)
}

/** The rows "@" offers for sessions, with what each says besides its title. It loads with the list: `import()`. */
export function sessionSuggestions(sessions: ReadonlyMap<string, { row: SessionRow }>, query: string, own?: string): Suggestion[] {
  const { beside: sideChats, projects } = useLists.getState()
  const { seen } = useArrangement.getState()
  const at = now()
  const others = elsewhere(useDirectory.getState().sessions.values(), sessions)
  return matchSessions<SessionRow | DirectorySession>([...[...sessions.values()].map(({ row }) => row), ...others], query, { own, sideChats }).map(({ row, match }) => {
    if ('reach' in row)
      return {
        id: `session:${row.id}`,
        insert: sessionMention(row.id, titleOf(row)),
        label: titleOf(row),
        group: 'Sessions',
        session: { tone: directoryTone(row.status), match, project: row.projectName ?? undefined, where: directoryWhere(row.kind), age: '' },
      }
    const parent = row.parent ? sessions.get(row.parent)?.row : undefined
    return {
      id: `session:${row.id}`,
      insert: sessionMention(row.id, titleOf(row)),
      label: titleOf(row),
      group: 'Sessions',
      session: {
        tone: standing(row, seen[row.id]).tone,
        match,
        project: projects.find(({ id }) => id === row.project)?.name,
        under: parent && titleOf(parent),
        where: row.where.kind === 'cloud' ? 'Cloud' : row.where.kind === 'server' ? (row.where.name ?? 'Server') : 'Local',
        age: age(millis(row.actedAt ?? row.updatedAt), at),
      },
    }
  })
}
