import { AlarmClock, Check, Inbox, Megaphone } from 'lucide-react'
import { RailList } from '@/features/sidebar'
import { navigate, useNavigation } from '@/models/navigation'
import { serviceIcon } from '@/features/service-icon'
import { ListRow, Swap } from '@/ui'
import { useCards, useUnread } from './data'
import { type View, VIEWS, viewOf } from './items'
import { useInbox } from './pages'
import { useWaiting } from './team'

export const ICONS: Record<View, typeof Inbox> = { you: Inbox, later: AlarmClock, updates: Megaphone, done: Check }
const LINEAR = serviceIcon('linear')

/** The Inbox's views and the person's issues, beside the rail. */
export function InboxList() {
  const shown = useNavigation((s) => (s.route.name === 'inbox' ? viewOf((s.route.params as { view?: string }).view) : null))
  const issues = useNavigation((s) => s.route.name === 'issues')
  const { needs, ready, later } = useCards()
  const asks = useWaiting(useInbox().data?.pages[0]?.items ?? []).asks.length
  const counts: Partial<Record<View, number>> = { you: needs.length + asks + ready.length, later: later.length, updates: useUnread() }
  return (
    <RailList title="Inbox">
      {VIEWS.map(({ id, label }) => (
        <ListRow
          key={id}
          icon={ICONS[id]}
          label={label}
          selected={shown === id}
          onClick={() => navigate('inbox', { view: id })}
          trailing={
            !!counts[id] && (
              <span className="text-xs text-faint tabular-nums">
                <Swap of={counts[id]}>{counts[id]}</Swap>
              </span>
            )
          }
        />
      ))}
      {/* Work that waits in another app. */}
      <ListRow icon={LINEAR} label="Linear issues" selected={issues} onClick={() => navigate('issues', {})} />
    </RailList>
  )
}
