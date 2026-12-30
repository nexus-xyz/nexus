import { useQuery } from '@tanstack/react-query'
import type { NotificationPage } from '@shared/rest/inbox'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { useEffect, useMemo } from 'react'
import { useTick } from '@/lib/useTick'
import { useAccess } from '@/models/access'
import { bySession, kept } from '@/models/kept'
import { isStart, useArrangement, useLists } from '@/models/sessions'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { type Card, type Cards, cardsOf, type Put } from './cards'
import { needsPerson } from './items'

const POLL = 60_000

/** The first page of what is unread. The rail's dot, the count and the Inbox (./pages.ts) share this one reading. */
export const NEWEST = { queryKey: ['inbox', 'newest'], queryFn: () => call('inbox.list', { unread: true }), refetchInterval: POLL, retry: false }
export function useNewest<T>(select: (page: NotificationPage) => T): T | undefined {
  const { signedIn } = useAccess()
  return useQuery({ ...NEWEST, enabled: signedIn, select }).data
}

/** How many updates are unread, as far as the first page says. What needs the person has a card, and is no update. */
export const useUnread = (): number => useNewest((page) => page.items.filter((item) => !needsPerson(item, now())).length) ?? 0

/** What the person did with the cards of their sessions, on this device. */
const usePuts = kept<Put>('inbox-cards', { session: bySession })
export const put = ({ session, at }: Pick<Card, 'session' | 'at'>, how: Put['how'] | undefined) => usePuts.put(session, how && { at, how, when: now() })

/** When the person put a card away. */
export const clearedAt = ({ session }: Pick<Card, 'session'>) => usePuts.getState()[session]?.when ?? 0

/** The person's sessions as cards. */
export function useCards(): Cards {
  const sessions = useLists((s) => s.sessions)
  const beside = useLists((s) => s.beside)
  const seen = useArrangement((s) => s.seen)
  const puts = usePuts()
  // A snoozed one comes back without a word from its server.
  useTick(POLL)
  const minute = Math.floor(now() / POLL)
  return useMemo(() => {
    const rows: SessionRow[] = []
    for (const [id, { row }] of sessions) if (!beside.has(id) && !isStart(id)) rows.push(row)
    return cardsOf(rows, { seen, puts, now: (minute + 1) * POLL })
  }, [sessions, beside, seen, puts, minute])
}

/** When the person last looked at the Inbox here. */
const useLooked = kept<number>('inbox-looked')
export const looked = () => useLooked.put('at', now())

/** Whether a card came since then: the rail's dot. News of the organization alone is no reason to look. */
export function useNewCards(): boolean {
  const { signedIn } = useAccess()
  const at = useLooked((s) => s.at)
  useEffect(() => {
    if (signedIn && at === undefined) looked()
  }, [signedIn, at])
  const { needs, ready } = useCards()
  const asked = useNewest((page) => page.items.some((item) => needsPerson(item, now()) && at !== undefined && Date.parse(item.at) > at)) ?? false
  return asked || (at !== undefined && [...needs, ...ready].some((card) => card.at > at))
}
