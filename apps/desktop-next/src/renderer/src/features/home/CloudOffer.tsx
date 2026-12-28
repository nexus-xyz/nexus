import { useQueryClient } from '@tanstack/react-query'
import { useEffect, useRef } from 'react'
import { PlanRow, useConnecting } from '@/features/plans'
import { lookAtAgents } from '@/models/agents'
import { offeredCloud, useCloudPlans } from '@/models/cloudPlans'
import { failed } from '@/models/notices'
import { cancelPlan, usePlans } from '@/models/plans'
import { call } from '@/services/platform'
import { Button } from '@/ui'
import { ACCESS } from './startWith'

/** The person brought this plan before they had an account. Offered once, the first time they pick the cloud. */
export function CloudOffer({ agent, onLogin }: { agent: string; onLogin(login: string): void }) {
  const client = useQueryClient()
  const makers = usePlans()
  const maker = makers?.find((one) => one.agent === agent)
  const connects = useConnecting(makers)
  const login = useCloudPlans().logins.find((one) => one.agent === agent)?.id
  const done = useRef(false)
  useEffect(lookAtAgents, [])
  useEffect(() => {
    if (!login || done.current) return
    done.current = true
    onLogin(login)
    offeredCloud(agent)
    // Their next sessions run on it too, unless they or their organization chose a payer.
    void client
      .fetchQuery(ACCESS)
      .then(async ({ agents }) => {
        if (!agents.some((one) => one.agent === agent && one.from === 'default' && one.route !== 'subscription')) return
        await call('agents.route', { agent, route: 'subscription' })
        await client.invalidateQueries({ queryKey: ACCESS.queryKey })
      })
      .catch(failed("Couldn't make your plan the default"))
  }, [login, agent, onLogin, client])
  if (!maker || login) return null
  return (
    <section aria-label={`${maker.plan} in the cloud`} className="animate-arrive mt-2 rounded-lg bg-card px-4 pb-2 ring-1 ring-ring-panel">
      <ul>
        <PlanRow maker={maker} connects={connects} cloudToo />
      </ul>
      <div className="flex justify-end">
        <Button size="sm" variant="ghost" onClick={() => (cancelPlan(agent), offeredCloud(agent))}>
          Not now
        </Button>
      </div>
    </section>
  )
}
