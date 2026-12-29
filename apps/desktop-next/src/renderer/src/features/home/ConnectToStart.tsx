import { type ReactNode, useEffect } from 'react'
import { useQuery } from '@tanstack/react-query'
import { AllowDevice, PlanRow, PlanWaiting, useConnecting } from '@/features/plans'
import { hasKey, throughNexus } from '@/lib/payers'
import { lookAtAgents } from '@/models/agents'
import { OWN_CLOUD } from '@shared/planLogins'
import { useCloudPlans, useKept, useOwnCloud } from '@/models/cloudPlans'
import { cancelPlan, usePlans } from '@/models/plans'
import { Button } from '@/ui'
import { ACCESS } from './startWith'

export interface ToStart {
  agent: string
  /** It cannot be connected now: the organization's key pays, or nothing starts. */
  off?: boolean
  /** The login that was picked. No other one goes on by itself. */
  plan?: string
  /** The login that pays now, null for Nexus, undefined when the person does not start. */
  answer(login: string | null | undefined): void
}
interface Props extends ToStart {
  /** The way on without the cloud. */
  here: ReactNode
}

/** The plan that a start waits for. Once it is connected the start goes on by itself. */
export function ConnectToStart({ agent, off, plan: picked, answer, here }: Props) {
  const makers = usePlans()
  const maker = makers?.find((one) => one.agent === agent)
  const connects = useConnecting(makers)
  const plans = useCloudPlans()
  const login = plans.logins.find((one) => one.agent === agent && (!picked || one.id === picked))?.id
  const allow = useKept(({ view }) => !!view?.confirm)
  const ownCloud = useOwnCloud()
  const access = useQuery({ ...ACCESS, retry: false }).data
  useEffect(lookAtAgents, [])
  // One that works again after it was off was not on the screen: the person looks and sends again.
  useEffect(() => void (login && answer(off ? undefined : login)), [login, off, answer])
  const plan = maker?.plan ?? (agent === 'codex' ? 'ChatGPT' : 'Claude')
  const leave = (to: null | undefined) => {
    cancelPlan(agent)
    answer(to)
  }
  return (
    <section aria-label={off ? `${plan} in the cloud` : `Connect ${plan}`} className="mt-2 flex flex-col gap-1 rounded-lg bg-card px-4 py-3 ring-1 ring-ring-panel">
      {off ? (
        <p className="pb-1 text-sm text-pretty text-foreground">{ownCloud ? OWN_CLOUD : `Your ${plan} plan can't be used in the cloud right now.`}</p>
      ) : allow ? (
        <AllowDevice>
          {({ label }, button) => (
            <div className="flex items-center gap-3 pb-1">
              <p className="min-w-0 flex-1 text-sm text-pretty text-muted-foreground">
                <span className="block text-foreground">{label}</span>
                Once, in your browser, before this device can use your {plan} plan in the cloud. This session starts right after.
              </p>
              {button}
            </div>
          )}
        </AllowDevice>
      ) : (
        <>
          <p className="text-sm text-pretty text-muted-foreground">{`Connect ${plan} once, and your cloud sessions run on your plan. This session starts right after.`}</p>
          <ul>{maker ? <PlanRow maker={maker} connects={connects} /> : <PlanWaiting />}</ul>
        </>
      )}
      <div className="flex justify-end gap-1.5">
        <Button size="sm" variant="ghost" onClick={() => leave(undefined)}>
          Not now
        </Button>
        {here}
        {hasKey(access, agent) !== false && (
          <Button size="sm" variant="ghost" onClick={() => leave(null)}>
            Use {throughNexus(agent)} this time
          </Button>
        )}
      </div>
    </section>
  )
}
