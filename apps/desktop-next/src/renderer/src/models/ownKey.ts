import { useQuery } from '@tanstack/react-query'
import { call } from '@/services/platform'
import { useAccess } from './access'
import { useAgents } from './agents'
import { useOffered } from './engineSettings'
import { useServerOf, useSessionRow } from './sessions'

// The organization's own provider key, for a session that started on the person's plan. Nothing here is ever done for the
// person: they press, for this one session, and the plan pays again once it resets.

export interface OwnKey {
  /** "your organization's key" */
  name: string
  /** It pays now, and the plan again from then on. */
  until?: string
}

/** The key that can pay for an open session, or does. Undefined: there is none, or the session keeps its payer. */
export function useOwnKey(session: string): OwnKey | undefined {
  const row = useSessionRow(session)
  const here = useServerOf(session) === 'local'
  const { signedIn, personal, orgName } = useAccess()
  const offered = useOffered('ownKey')
  const onPlan = !!row?.details?.provider?.startsWith('subscription')
  const until = row?.details?.planAgent ? undefined : (row?.details?.planPaysFrom ?? undefined)
  // The engine moves a running conversation to another login only for these agents.
  const moves = useAgents((s) => !!s.agents?.find(({ agent }) => agent === row?.agent)?.can?.includes('moveSession'))
  const asks = here && !!offered && signedIn && (until !== undefined || (onPlan && moves))
  const access = useQuery({ queryKey: ['agents-access'], queryFn: () => call('agents.access'), enabled: asks, retry: false }).data
  if (!asks) return undefined
  const pays = access?.agents.find(({ agent }) => agent === row?.agent)?.routes.some(({ route, available, access }) => route === 'gateway' && available && access === 'byok')
  if (!until && !pays) return undefined
  return { name: personal || !orgName ? 'your own key' : "your organization's key", until }
}
