import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { movedAt, type Seen, statusOf } from '@shared/view-models/attention'
import { millis, optionalMillis } from '@shared/view-models/time'

// Which sessions have a card in the Inbox: those that wait for the person, and those that finished and that nobody
// looked at. A card is about how a session stands now, so each session has one, and what an agent did before is no
// card. Nothing here asks an agent for more than it says by itself.

/** What the person did with a card. It holds until the session moves again. */
export interface Put {
  /** When the session had last moved. */
  at: number
  /** `kept`: they opened the session from its card, which stays for when they come back. */
  how: 'done' | 'kept'
  when: number
}
export type Puts = Readonly<Record<string, Put | undefined>>

export interface Card {
  session: string
  row: SessionRow
  /** When it last moved. */
  at: number
  kind: 'asks' | 'failed' | 'ready'
}
export interface Cards {
  /** The one that waits longest is first, so a new one never takes the place of another under the pointer. */
  needs: Card[]
  /** The newest first. */
  ready: Card[]
  /** The soonest to come back first. */
  later: Card[]
  done: Card[]
}

const WEEK = 7 * 24 * 60 * 60 * 1000

export function cardsOf(rows: readonly SessionRow[], { seen, puts, now }: { seen: Seen; puts: Puts; now: number }): Cards {
  const cards: Cards = { needs: [], ready: [], later: [], done: [] }
  for (const row of rows) {
    if (row.archived) continue
    const [status, at] = [statusOf(row), movedAt(row)]
    const card = (kind: Card['kind']): Card => ({ session: row.id, row, at, kind })
    // A turn can fail in a session that goes on.
    const kind = status === 'approval' ? 'asks' : status === 'error' || row.lastTurn?.state === 'failed' ? 'failed' : 'ready'
    if ((optionalMillis(row.listing?.snoozedUntil) ?? 0) > now) {
      cards.later.push(card(kind))
      continue
    }
    if (status === 'approval') {
      cards.needs.push(card('asks'))
      continue
    }
    // Its parent tells what came of it. One at the limit of a plan goes on by itself, and so does one that waits for its own work.
    if (status === 'running' || status === 'starting' || row.parent || row.listing?.settled || row.limited || row.background?.waits) continue
    if (now - at > WEEK || (status === 'idle' && at <= millis(row.createdAt))) continue
    const put = puts[row.id]
    const holds = put !== undefined && put.at >= at
    if (holds && put.how === 'done') cards.done.push(card(kind))
    else if (holds || at > (seen[row.id] ?? Infinity)) (kind === 'failed' ? cards.needs : cards.ready).push(card(kind))
  }
  const wakes = ({ row }: Card) => optionalMillis(row.listing?.snoozedUntil) ?? 0
  cards.needs.sort((a, b) => a.at - b.at)
  cards.ready.sort((a, b) => b.at - a.at)
  cards.later.sort((a, b) => wakes(a) - wakes(b))
  cards.done.sort((a, b) => puts[b.session]!.when - puts[a.session]!.when)
  return cards
}

/** How many of the first cards are large, so that no row of the grid has a hole: two in a row, then three. */
export const largeOf = (count: number) => (count <= 2 || count === 4 ? count : count % 3 === 2 ? 2 : count % 3 === 1 ? 4 : 0)

/** What a press on the card's button says to the agent. Undefined: there is nothing to say, and the card is done. */
export interface Word {
  label: string
  says: string
}
export const SHIP: Word = { label: 'Ship', says: 'Looks good. Go ahead and ship it.' }
export const GO: Word = { label: 'Go ahead', says: 'Yes, go ahead.' }

/** `changes`: it changed files, or has a pull request that is open. */
export const wordOf = ({ changes, asks }: { changes: boolean; asks: boolean }): Word | undefined => (changes ? SHIP : asks ? GO : undefined)
