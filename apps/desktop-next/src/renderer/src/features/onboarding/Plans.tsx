import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { LocalBanner } from '@/features/local-banner'
import { inOrder, isConnected, PlanRow, PlanWaiting, useConnecting } from '@/features/plans'
import { useOffline } from '@/features/safety'
import { signOut, useSignedIn } from '@/models/account'
import { useConnection } from '@/models/connection'
import { plain } from '@/models/desktop'
import { useKept, useOwnCloud } from '@/models/cloudPlans'
import { type PlanMaker, usePlans } from '@/models/plans'
import { call, platform } from '@/services/platform'
import { keepsLogins } from '@shared/planLogins'
import { toPlans, without } from './plansStep'
import { on, settled, StepFrame } from './StepFrame'

const connectedOf = (makers: readonly PlanMaker[]) => makers.flatMap(({ agent, accounts }) => accounts.filter(({ connected }) => connected).map(({ id }) => `${agent}:${id}`))

/** As many as there usually are, so that nothing moves under the pointer when they come. */
const WAITING = [0, 1, 2, 3]

/** The person's own subscriptions. Connected: they run the person's sessions, in the cloud too once there is an account. */
export function Plans() {
  const client = useQueryClient()
  const offline = useOffline()
  const signedIn = !!useSignedIn()
  const engine = useConnection((s) => s.state)
  const access = useQuery({ queryKey: ['agents-access'], queryFn: () => call('agents.access'), retry: false, enabled: signedIn })
  const plans = usePlans()
  const ownCloud = useOwnCloud()
  /** What was connected when the step opened. */
  const [had, setHad] = useState<readonly string[]>()
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string>()
  // In a browser there is no computer to sign in on: only what the server keeps for cloud sessions.
  const computer = platform().has.localEngine
  const kept = useKept((s) => s.view)
  const known = computer || (!!kept && !kept.reading)
  const makers = known ? plans && inOrder(plans).filter(({ agent }) => computer || keepsLogins(kept?.offers[agent])) : undefined
  const connects = useConnecting(makers)
  const allowed = access.data?.plansAllowed !== false

  if (plans && !had) setHad(connectedOf(plans))
  const next = async () => {
    const joined = plans && had ? plans.filter(({ agent, accounts }) => accounts.some(({ id, connected }) => connected && !had.includes(`${agent}:${id}`))).map(({ agent }) => agent) : []
    const changes = access.data && plans ? toPlans(access.data, plans, joined) : []
    setSaving(true)
    setError(undefined)
    try {
      for (const change of changes) await call('agents.route', change)
      settled('plan')
      on('plan')
    } catch (refused) {
      setError(`Couldn't save it. ${plain(refused).message}`)
      setSaving(false)
    } finally {
      if (changes.length) void client.invalidateQueries({ queryKey: ['agents-access'] })
    }
  }
  const up = !computer || engine === 'ready' || engine === 'starting'
  const some = !!makers?.some(isConnected)
  const under = some || (up && !makers && allowed) ? undefined : !signedIn ? 'No subscription? With an account you can add a provider key, or work with Nexus.' : offline ? "You're offline. You can do this later." : access.error ? "Couldn't check billing for your agents. You can set it later in Settings › Agents and plans." : without(access.data)
  return (
    <StepFrame
      step="plan"
      title="Connect your subscriptions"
      waits={!!connects.agent}
      done={some}
      error={error}
      // Without an account this is the first step, and the way back is the door.
      back={signedIn ? undefined : { run: () => void signOut() }}
      next={{ label: 'Continue', run: () => void next(), busy: saving, disabled: signedIn && access.isPending }}
      body={
        <>
          <div className="empty:hidden">
            <LocalBanner />
          </div>
          {!allowed ? (
            <p className="rounded-md px-4 py-3 text-sm text-pretty text-muted-foreground bg-sunk shadow-sunk">Your organization doesn&apos;t allow personal subscriptions, so it pays for your agents.</p>
          ) : (
            up && (
              <ul aria-label="Your subscriptions" className="scroll-y max-h-[max(9rem,min(24rem,calc(100vh-25rem)))] divide-y divide-border rounded-md bg-sunk px-4 shadow-sunk">
                {makers ? makers.map((maker) => <PlanRow key={maker.agent} maker={maker} connects={connects} locked={maker.forbidden} />) : WAITING.slice(computer ? 0 : 2).map((one) => <PlanWaiting key={one} />)}
              </ul>
            )
          )}
          {allowed && under && !connects.agent && <p className="-mt-2 text-sm text-pretty text-muted-foreground">{under}</p>}
        </>
      }
    >
      {!computer ? 'Use the plans you already pay for in your cloud sessions.' : signedIn && !ownCloud && makers?.every(({ onlyHere }) => !onlyHere) ? 'Use the plans you already pay for, here and in the cloud.' : 'Use the plans you already pay for, on this computer.'}
    </StepFrame>
  )
}
