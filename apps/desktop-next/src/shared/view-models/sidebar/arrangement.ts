// What the person chose about their sidebar, as this device keeps it. A pin, a snooze and a settle belong to the
// session's row. This device's own ones count only for a session on an older server. A port of arrangement.rs.
import { asksOf } from '../attention'
import type { SessionRow } from '../../nexus-kit/protocol/types'
import type { Seen } from '../attention'
import { optionalMillis, wireTime } from '../time'

/** The section for the sessions in no project. The person can rename and move it, not delete it. */
export const DEFAULT_SECTION = 'default'
export const DEFAULT_SECTION_NAME = 'General'

export interface Section {
  id: string
  name: string
}

export interface PutAside {
  /** Snoozed until this time, in ms. A time in the past is awake. */
  snoozedUntil?: number
  settled?: boolean
}

/** Plain JSON, so it saves as it is. A group's key is `gw:<project id>` or `section:<section id>`. */
export interface Arrangement {
  sections: Section[]
  /** The section each filed session is in. */
  inSection: Record<string, string>
  /** Sections and projects in one order, by key. */
  groupOrder: string[]
  /** Each group's dragged order of sessions, by the group's key. */
  sessionOrder: Record<string, string[]>
  pinnedSessions: string[]
  /** By project id. */
  pinnedProjects: string[]
  /** Folded groups, by key. */
  folded: string[]
  /** Groups that show every row, by key. */
  showAll: string[]
  /** Sessions whose subsessions are folded. */
  foldedSessions: string[]
  /** Subsessions the person moved to the top level. */
  detached: string[]
  aside: Record<string, PutAside>
  seen: Seen
}

export const emptyArrangement = (): Arrangement => ({
  sections: [],
  inSection: {},
  groupOrder: [],
  sessionOrder: {},
  pinnedSessions: [],
  pinnedProjects: [],
  folded: [],
  showAll: [],
  foldedSessions: [],
  detached: [],
  aside: {},
  seen: {},
})

/** Where `row` is put aside: as its own row says, else as this device does. */
export function putAside(arrangement: Arrangement, row: SessionRow): PutAside {
  const kept = arrangement.aside[row.id]
  return ownAside(row) ?? (kept ? asideAfter(kept, row) : {})
}

export const isPinned = (arrangement: Arrangement, row: SessionRow): boolean => row.listing?.pinned === true || arrangement.pinnedSessions.includes(row.id)

/** `updateSession`'s arguments for a pin, a snooze or a settle that only this device keeps. */
export interface Move {
  session: string
  pinned?: true
  settled?: true
  snoozedUntil?: string
}

/** What this device keeps for sessions whose server now keeps it. Send each, then give the answers to `follow`. */
export function moves(arrangement: Arrangement, rows: readonly SessionRow[], now: number): Move[] {
  return rows
    .filter((row) => row.listing)
    .map((row) => {
      const aside = ownAside(row) ? {} : putAside(arrangement, row)
      const move: Move = { session: row.id }
      if (!row.listing?.pinned && arrangement.pinnedSessions.includes(row.id)) move.pinned = true
      if (aside.settled) move.settled = true
      if (aside.snoozedUntil !== undefined && aside.snoozedUntil > now) move.snoozedUntil = wireTime(aside.snoozedUntil)
      return move
    })
    .filter((move) => Object.keys(move).length > 1)
}

/** Forgets what a session's own row says now, and what ended by itself. The same object when nothing changed. */
export function follow(arrangement: Arrangement, rows: readonly SessionRow[]): Arrangement {
  let next = arrangement
  for (const row of rows) {
    if (row.listing?.pinned && next.pinnedSessions.includes(row.id)) {
      next = { ...next, pinnedSessions: next.pinnedSessions.filter((id) => id !== row.id) }
    }
    const kept = next.aside[row.id]
    if (!kept) continue
    const after = ownAside(row) ? {} : asideAfter(kept, row)
    if (after.snoozedUntil === kept.snoozedUntil && !!after.settled === !!kept.settled) continue
    const { [row.id]: _, ...others } = next.aside
    next = { ...next, aside: after.settled || after.snoozedUntil !== undefined ? { ...others, [row.id]: after } : others }
  }
  return next
}

/** A prompt wakes a snoozed session, and a new turn brings a settled one back. */
function asideAfter({ snoozedUntil, settled }: PutAside, row: SessionRow): PutAside {
  const works = row.busy || row.state === 'starting' || asksOf(row) > 0
  const after: PutAside = {}
  if (snoozedUntil !== undefined && asksOf(row) === 0) after.snoozedUntil = snoozedUntil
  if (settled && !works) after.settled = true
  return after
}

/** Where the row itself says it is put aside. Undefined: it does not, or its server does not keep it. */
function ownAside({ listing }: SessionRow): PutAside | undefined {
  const snoozedUntil = optionalMillis(listing?.snoozedUntil)
  if (!listing || (snoozedUntil === undefined && !listing.settled)) return undefined
  return { snoozedUntil, settled: listing.settled }
}
