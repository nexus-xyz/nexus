import { BellDot, Bot, Inbox, Mail, Settings } from 'lucide-react'
import { RailList } from '@/features/sidebar'
import { navigate, useNavigation } from '@/models/navigation'
import { serviceIcon } from '@/features/service-icon'
import { ListRow } from '@/ui'
import { useUnread } from './data'
import { type View, VIEWS } from './items'

const ICONS = { all: Inbox, needs: BellDot, agents: Bot, system: Settings, unread: Mail }
const LINEAR = serviceIcon('linear')

/** The Inbox's views and the person's issues, beside the rail. */
export function InboxList() {
  const shown = useNavigation((s) => (s.route.name === 'inbox' ? ((s.route.params as { view?: View }).view ?? 'all') : null))
  const issues = useNavigation((s) => s.route.name === 'issues')
  const unread = useUnread()
  return (
    <RailList title="Inbox">
      {VIEWS.map((view) => (
        <ListRow key={view.id} icon={ICONS[view.id]} label={view.label} selected={shown === view.id} onClick={() => navigate('inbox', { view: view.id })} trailing={view.id === 'unread' && unread > 0 && <span className="text-xs text-faint tabular-nums">{unread}</span>} />
      ))}
      {/* Work that waits in another app. */}
      <ListRow icon={LINEAR} label="Linear issues" selected={issues} onClick={() => navigate('issues', {})} />
    </RailList>
  )
}
