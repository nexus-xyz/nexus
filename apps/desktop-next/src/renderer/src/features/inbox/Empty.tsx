import { Inbox } from 'lucide-react'
import { useOutcome } from '@/features/session'
import { cn } from '@/lib/cn'
import { navigate } from '@/models/navigation'
import { useLists } from '@/models/sessions'
import { now } from '@/services/core'
import { AgentMark, Icon, ListRow, StatusMark } from '@/ui'
import type { Card } from './cards'
import { Glance } from './Glance'

const PLACES = ['left-16 -top-1 z-1', 'left-0 top-2 -rotate-6', 'right-0 top-2 rotate-6']
function Print({ card, at }: { card: Card; at: number }) {
  const { data } = useOutcome(card.session, card.at)
  return (
    <span className={cn('absolute w-40 overflow-hidden rounded-md shadow-pop ring-1 ring-ring-panel', PLACES[at])}>
      <Glance outcome={data} className="aspect-[16/10] w-full" />
    </span>
  )
}

const DAY = 24 * 60 * 60 * 1000
/** How many of the agents that work are named. */
const MOST = 5

/** Nothing waits. What the person cleared today lies there, and who works on for them. */
export function Empty({ done, clearedAt }: { done: readonly Card[]; clearedAt(card: Card): number }) {
  const sessions = useLists((s) => s.sessions)
  const beside = useLists((s) => s.beside)
  const today = new Date(now()).setHours(0, 0, 0, 0)
  const cleared = done.filter((card) => clearedAt(card) >= today && now() - clearedAt(card) < DAY)
  const busy = [...sessions.values()].map(({ row }) => row).filter((row) => row.busy && !row.parent && !row.archived && !beside.has(row.id))
  return (
    <div className="animate-fade flex min-h-full flex-col items-center justify-center py-12">
      {cleared.length >= 3 ? (
        <div className="relative h-32 w-72">
          {cleared.slice(0, 3).map((card, at) => (
            <Print key={card.session} card={card} at={at} />
          ))}
        </div>
      ) : (
        <span className="flex size-12 items-center justify-center rounded-lg bg-well text-icon">
          <Icon icon={Inbox} size={24} />
        </span>
      )}
      <h2 className="mt-5 text-lg font-semibold">All caught up</h2>
      {cleared.length > 0 && <p className="mt-1 text-sm text-muted-foreground">You cleared {cleared.length === 1 ? 'one thing' : `${cleared.length} things`} today.</p>}
      {busy.length > 0 && (
        <ul aria-label="Working now" className="mt-7 flex w-90 max-w-full flex-col gap-px rounded-lg bg-well p-2">
          {busy.slice(0, MOST).map((row) => (
            <li key={row.id}>
              <ListRow lead={<AgentMark of={row.agent} />} label={row.title || 'Untitled session'} trailing={<StatusMark mark="running" />} onClick={() => navigate('session', { session: row.id })} />
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}
