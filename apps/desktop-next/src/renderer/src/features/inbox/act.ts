import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { trySend, updateSession } from '@/models/sessions'
import { wakeText } from '@/models/snooze'
import { now } from '@/services/core'
import type { Card, Word } from './cards'
import { put } from './data'

// What the buttons of a card do. The card goes at once, and comes back when the session refuses.

const titleOf = ({ row }: Card) => row.title || 'Untitled session'

/** Tells the agent, which does the rest: it merges, releases or goes on, as it does when the person writes it. */
export async function tell(card: Card, says: string, did: string) {
  put(card, 'done')
  if ((await trySend(card.session, says)) === 'refused') return put(card, undefined)
  notify(`${did} “${titleOf(card)}”`, { tone: 'success', about: `inbox ${card.session}`, action: { label: 'Open', run: () => navigate('session', { session: card.session }) } })
}
export const press = (card: Card, word: Word) => tell(card, word.says, word.label === 'Ship' ? 'Shipping' : 'Told the agent to go ahead with')

export function done(card: Card) {
  put(card, 'done')
  notify(`Done with “${titleOf(card)}”`, { about: `inbox ${card.session}`, action: { label: 'Undo', run: () => putBack(card) } })
}

const NEVER = '1970-01-01T00:00:00Z'
export async function later(card: Card, at: number) {
  if (!(await updateSession(card.session, { snoozedUntil: new Date(at).toISOString() }))) return
  put(card, 'kept')
  notify(`“${titleOf(card)}” waits in Later until ${wakeText(at, now())}`, { about: `inbox ${card.session}`, action: { label: 'Undo', run: () => wake(card) } })
}
/** Takes a card back out of Later. */
export const wake = ({ session }: Card) => void updateSession(session, { snoozedUntil: NEVER })
/** Takes a card back out of Done. */
export const putBack = (card: Card) => put(card, 'kept')

/** Opens the session itself. Its card stays for when the person comes back, unless they went on there. */
export function open(card: Card) {
  put(card, 'kept')
  navigate('session', { session: card.session })
}
