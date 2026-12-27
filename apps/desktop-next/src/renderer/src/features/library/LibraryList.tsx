import { Building2, Clock, UserRound, Users } from 'lucide-react'
import { RailList } from '@/features/sidebar'
import { useAccess } from '@/models/access'
import { navigate, useNavigation } from '@/models/navigation'
import { ListRow } from '@/ui'
import { tabOf, tabsFor } from './items'

const ICONS = { recent: Clock, yours: UserRound, shared: Users, org: Building2 }

/** The parts of Artifacts, beside the rail. */
export function LibraryList() {
  const shown = useNavigation((s) => (s.route.name === 'library' ? tabOf((s.route.params as { tab?: string }).tab) : null))
  const { personal } = useAccess()
  return (
    <RailList title="Artifacts">
      {tabsFor(personal).map((tab) => (
        <ListRow key={tab.id} icon={ICONS[tab.id]} label={tab.label} selected={shown === tab.id} onClick={() => navigate('library', { tab: tab.id })} />
      ))}
    </RailList>
  )
}
