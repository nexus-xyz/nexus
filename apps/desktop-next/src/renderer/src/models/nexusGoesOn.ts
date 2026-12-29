import { useQuery } from '@tanstack/react-query'
import { call } from '@/services/platform'
import { useAccess } from './access'
import { useBudget } from './budget'
import { useOffered } from './engineSettings'
import { configureSession, useServerOf, useSessionRow } from './sessions'

// Nexus's own agent goes on with a session that waits for the person's plan, on Nexus credits, where the organization has
// no provider key of its own. Only by a press, for this one session. The agent from before goes on once the plan resets.

export interface NexusGoesOn {
  /** The session waits, and one press lets Nexus go on. */
  can: boolean
  /** Nexus has it now: until then, and the agent that has it after that. */
  until?: string
  back?: string
}

export function useNexusGoesOn(session: string): NexusGoesOn {
  const row = useSessionRow(session)
  const here = useServerOf(session) === 'local'
  const { signedIn } = useAccess()
  const offered = useOffered('nexusGoesOn')
  const { provider, planAgent, planPaysFrom } = row?.details ?? {}
  const asks = here && !!offered && signedIn && !!row?.limited && !!provider?.startsWith('subscription')
  const access = useQuery({ queryKey: ['agents-access'], queryFn: () => call('agents.access'), enabled: asks, retry: false }).data
  const spent = useBudget(asks)?.spent
  if (planAgent) return { can: false, until: planPaysFrom ?? undefined, back: planAgent }
  const ownKey = access?.agents.find(({ agent }) => agent === row?.agent)?.routes.some(({ route, access }) => route === 'gateway' && access === 'byok')
  // The agent is still at work beside the turn that ended, so it cannot be replaced yet.
  return { can: asks && !!access && !ownKey && !spent && !row.background }
}

/** The press. `model`: another one than the session had, picked with it. */
export async function letNexusGoOn(session: string, model?: string) {
  if ((await configureSession(session, { via: 'nexusAgent' })) && model) await configureSession(session, { model })
}
