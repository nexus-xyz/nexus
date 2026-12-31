// Which sessions "@" offers, in which order. The same as Nexus GPUI's picker: what starts with the words first, then
// what has a word that starts with them, then what holds them anywhere; the newest first within each.

import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { millis } from '@shared/view-models'
import { age } from '@/lib/format'
import { useArrangement, useLists } from '@/models/sessions'
import { now } from '@/services/core'
import { sessionMention } from '@/lib/mentionTokens'
import { standing } from '@/features/mentions'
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

export interface Found {
  row: SessionRow
  /** In the title, or undefined when only its own name matched. */
  match?: Match
}

/** The sessions to offer for `query`. Never the session the message goes to, a side chat or an archived one. */
export function matchSessions(rows: Iterable<SessionRow>, query: string, { own, sideChats }: { own?: string; sideChats: { has(id: string): boolean } }): Found[] {
  const q = query.trim()
  const found: (Found & { tier: number; at: number })[] = []
  for (const row of rows) {
    if (row.id === own || row.archived || sideChats.has(row.id)) continue
    const title = row.title.trim() || 'New session'
    const inTitle = matchIn(title, q)
    const inName = row.name ? matchIn(row.name, q) : undefined
    const tier = Math.min(inTitle?.tier ?? 3, inName?.tier ?? 3)
    if (tier > 2) continue
    found.push({ row, match: inTitle && q ? inTitle : undefined, tier, at: millis(row.updatedAt) })
  }
  found.sort((a, b) => (q ? a.tier - b.tier : 0) || b.at - a.at)
  return found.slice(0, q ? SESSIONS_MATCHED : SESSIONS_LATEST).map(({ row, match }) => ({ row, match }))
}

const titleOf = (row: SessionRow) => row.title.trim() || 'New session'

/** The rows "@" offers for sessions, with what each says besides its title. It loads with the list: `import()`. */
export function sessionSuggestions(sessions: ReadonlyMap<string, { row: SessionRow }>, query: string, own?: string): Suggestion[] {
  const { beside: sideChats, projects } = useLists.getState()
  const { seen } = useArrangement.getState()
  const at = now()
  return matchSessions([...sessions.values()].map(({ row }) => row), query, { own, sideChats }).map(({ row, match }) => {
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
