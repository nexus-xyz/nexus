import { useEffect } from 'react'
import { lookAtAgents, useAgents } from '@/models/agents'
import { navigate } from '@/models/navigation'

/** Without an account the person's own agents do the work: says what is missing while none of them can. */
export function OwnPlanHint({ agent }: { agent: string | null | undefined }) {
  useEffect(lookAtAgents, [])
  const agents = useAgents((s) => s.agents)
  // Until each was read, nobody can say that something is missing.
  if (!agents?.length || agents.some(({ checkedAt }) => !checkedAt)) return null
  const here = agents.filter(({ install }) => install.state !== 'missing')
  const runs = here.find((one) => one.agent === agent)
  // One with no plan of its own, such as OpenCode, has its own ways to pay.
  if (here.length && (!runs?.plan || runs.accounts?.some(({ state }) => state === 'signedIn' || state === 'apiKey'))) return null
  return (
    <p className="mt-3 flex min-h-5 items-center justify-center gap-1.5 text-center text-sm text-muted-foreground">
      {here.length ? `${runs!.name} runs on your own ${runs!.plan} plan.` : 'No coding agent is installed on this computer yet.'}
      <button type="button" onClick={() => navigate('settings', { section: 'agents' })} className="transition-state shrink-0 rounded-xs text-foreground hover:underline">
        {here.length ? 'Connect it' : 'Install one'}
      </button>
    </p>
  )
}
