import { Activity, type ComponentType, memo, type ReactNode, Suspense, useState } from 'react'
import { cn } from '@/lib/cn'
import { useMachines } from '@/features/cloud-machines'
import { SetupChecklist } from '@/features/onboarding'
import { TeamSection } from '@/features/team'
import { useSignedIn } from '@/models/account'
import { type RouteName, useRoute } from '@/models/navigation'
import { routes } from '@/models/navigation/route'
import { railTabs } from '@/models/registry'
import { useLists } from '@/models/sessions'
import { RAIL, useSettings } from '@/models/settings'
import { Turn } from '@/ui'
import { tabOf, useShownTabs } from '../rail'
import { Loading } from './Loading'
import { Rail } from './Rail'
import { RailList } from './RailList'

/** The sidebar's list, at the start of the window's card. `floats`: it lies over the page as a card of its own, with the
 *  rail in it, and `head` is room for the window's buttons there. */
export function Sidebar({ floats, head }: { floats?: boolean; head?: boolean }) {
  const now = useRoute().name
  const Own = routes.get(now)?.list as ComponentType | undefined
  // Under Settings, which has the whole card for its own list, the app's list stays as it was left: its tab, its scroll and
  // what is open in it.
  const [was, setWas] = useState(Own ? undefined : now)
  if (!Own && was !== now) setWas(now)
  const route = Own ? was : now
  return (
    <nav aria-label="Sessions" className={cn('flex min-h-0 flex-1 flex-col', floats ? 'floats overflow-clip rounded-md bg-menu [--color-sidebar-fade:var(--color-menu)] shadow-pop ring-1 ring-ring-menu' : 'border-r border-border pt-0.5')}>
      {/* Also a place to drag the window by. */}
      {head && <div aria-hidden className="drag h-11 shrink-0" />}
      <Turn deep={!!Own} className="relative flex min-h-0 flex-1 flex-col">
        {route && (
          <div key="app" inert={!!Own} className="contents">
            <Activity mode={Own ? 'hidden' : 'visible'}>
              <Tabs route={route} rail={floats} />
            </Activity>
          </div>
        )}
        {/* It says how to get back. */}
        {Own && (
          <div key="own" className="flex min-h-0 flex-1 flex-col">
            <Suspense fallback={<i data-coming hidden />}>
              <Own />
            </Suspense>
          </div>
        )}
      </Turn>
    </nav>
  )
}

/** The list of the picked tab, and the rail beside it where it has no place of its own. Not drawn again when it only goes out of sight. */
const Tabs = memo(function Tabs({ route, rail }: { route: RouteName; rail?: boolean }) {
  // Its rows say which cloud machines sleep.
  useMachines(useLists((s) => [...s.sessions.values()].some(({ row }) => row.where.kind === 'cloud' && row.kind !== 'chat')))
  const team = useSettings((s) => s.team)
  const owed = useSettings((s) => s.setupLeft.length > 0)
  const { shown, marked, empty } = useTabs(route)
  const List = (marked ?? shown[0])?.list as ComponentType | undefined
  return (
    <div className="flex min-h-0 flex-1">
      {rail && <Rail tabs={shown} showing={marked?.id ?? ''} />}
      <div id="rail-panel" role="tabpanel" aria-labelledby={marked ? `rail-${marked.id}` : undefined} className="flex min-w-0 flex-1 flex-col">
        <Suspense fallback={<RailList title={marked?.label ?? ''}><Loading /></RailList>}>{empty ? <RailList title={empty.label}>{null}</RailList> : List && <List />}</Suspense>
        {/* Who works on what belongs to Work. Under channels or the Inbox it reads as one of their rows. */}
        {team && marked?.id === 'work' && <Suspense><TeamSection /></Suspense>}
        {owed && <Suspense><SetupChecklist /></Suspense>}
      </div>
    </div>
  )
})

function useTabs(route: RouteName) {
  const signedIn = useSignedIn() !== null
  const tabs = useShownTabs(railTabs.use())
  // Without an account a tab that needs one stays where its page says what it is. The others are left out.
  const locked = (tab: (typeof tabs)[number]) => !signedIn && !!tab.account
  const shown = tabs.filter((tab) => !locked(tab) || routes.get(tab.routes.at(-1)!)?.needs === tab.id)
  const marked = tabOf(shown, route)
  return { shown, marked, empty: marked && locked(marked) ? marked : undefined }
}

/** The rail on the window's ground, beside the card. It stays when the list is folded and in Settings. `head`: what stands over it. */
export function SidebarRail({ head }: { head?: ReactNode }) {
  return (
    <nav aria-label="Main" className="flex shrink-0 flex-col items-center" style={{ width: RAIL }}>
      {head && <div className="flex shrink-0 flex-col items-center gap-1.5 pt-1.5 pb-2">{head}</div>}
      <GroundRail route={useRoute().name} />
    </nav>
  )
}
const GroundRail = memo(function GroundRail({ route }: { route: RouteName }) {
  const { shown, marked } = useTabs(route)
  return <Rail tabs={shown} showing={marked?.id ?? ''} ground />
})
