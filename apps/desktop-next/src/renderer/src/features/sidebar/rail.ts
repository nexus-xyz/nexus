import type { RailTab } from '@/models/registry'
import type { RouteName } from '@/models/navigation'

// Which tab of the rail is marked. It is not kept anywhere: the page that is open says it, so the mark and the list
// are right after a link, a command, Back and a restart.

/** The tab whose page is open. None on a page of no tab, such as Settings. */
export const tabOf = <Tab extends Pick<RailTab, 'routes'>>(tabs: readonly Tab[], route: RouteName) => tabs.find((tab) => tab.routes.includes(route))

/** The tabs that have something to be there for. The registry's list does not change, so the hooks stay in order. */
export function useShownTabs(tabs: readonly RailTab[]): readonly RailTab[] {
  const hidden = new Set<string>()
  // eslint-disable-next-line react-hooks/rules-of-hooks -- the same tabs in the same order in every render
  for (const { id, useShown } of tabs) if (useShown && !useShown()) hidden.add(id)
  return tabs.filter(({ id }) => !hidden.has(id))
}
