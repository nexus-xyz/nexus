import { ExternalLink } from 'lucide-react'
import { useEffect, useRef } from 'react'
import { openSignIn } from '@/models/agents'
import { signInOn, stopSignInOn, useMachineAgent } from '@/models/machineAgents'
import { OLDER } from '@/models/older'
import { useKept } from '@/models/cloudPlans'
import { navigate } from '@/models/navigation'
import { givePlan, useDelivery } from '@/models/plans'
import { useMachine } from '@/features/cloud-machines'
import { Button } from '@/ui'
import { Code, Line } from './ConnectingPlan'

/** A cloud session whose machine gets the person's plan from this app: only what they must do, or what went wrong. */
export function MachinePlan({ session }: { session: string }) {
  const state = useMachine(session)?.state
  const before = useRef(state)
  // Connected while the session waits.
  const has = useKept(({ view }) => !!view?.approvals.some(({ agent, kept }) => agent === 'claude' && kept === 'computer'))
  // First this device needs its person's yes, which the session asks for by itself.
  const waits = useKept(({ view }) => !!view?.confirm)
  useEffect(() => {
    if (waits) return
    givePlan(session, state === 'ready' && !!before.current && before.current !== 'ready')
    before.current = state
  }, [session, state, has, waits])
  const now = useDelivery(session)
  const plan = now?.agent === 'codex' ? 'ChatGPT' : 'Claude'
  if (now?.state === 'failed')
    return (
      <Box label={plan}>
        <Line words={`${now.why ?? `Your ${plan} plan didn't reach this cloud machine.`} The session can't use it yet.`} alert>
          <Button size="sm" onClick={() => givePlan(session)}>
            Try again
          </Button>
        </Line>
      </Box>
    )
  if (now?.state === 'missing')
    return (
      <Box label={plan}>
        <Line words={has ? 'This session waits for your Claude plan. Open Nexus where you started the session.' : 'This session waits for your Claude plan. Open Nexus where you connected it, or connect it here.'}>
          {!has && (
            <Button size="sm" onClick={() => navigate('settings', { section: 'agents' })}>
              Connect Claude
            </Button>
          )}
        </Line>
      </Box>
    )
  return now?.state === 'code' && now.machine ? <ByCode key={now.machine} machine={now.machine} agent={now.agent} plan={plan} /> : null
}

const Box = ({ label, children }: { label: string; children: React.ReactNode }) => (
  <section aria-label={`${label} on this machine`} className="animate-arrive rounded-lg bg-card px-4 pt-3 ring-1 ring-ring-panel">
    {children}
  </section>
)

export function ByCode({ machine, agent, plan }: { machine: string; agent: string; plan: string }) {
  const { status, old } = useMachineAgent(machine, agent)
  const signIn = status?.signIn
  const inside = status?.accounts?.some(({ state }) => state === 'signedIn')
  const over = !!signIn && !['starting', 'waiting', 'reading'].includes(signIn.state)
  // The person started this session, so the code comes without another press. Once: after that they ask for it.
  const asked = useRef(false)
  const asks = !!status?.checkedAt && !inside && !signIn
  useEffect(() => {
    if (!asks || asked.current) return
    asked.current = true
    signInOn(machine, agent)
  }, [asks, machine, agent])
  if (inside) return null
  if (old)
    return (
      <Box label={plan}>
        <Line words={`${OLDER} Update Nexus to sign in on this machine.`} alert />
      </Box>
    )
  if (!status) return null
  const again = (
    <Button size="sm" onClick={() => signInOn(machine, agent)}>
      Get a new code
    </Button>
  )
  return (
    <Box label={plan}>
      {signIn?.code && !over ? (
        <>
          <p className="pb-2.5 text-sm text-pretty text-foreground">Your session starts once this cloud machine is on your {plan} plan.</p>
          <Code
            key={signIn.code}
            plan={plan}
            code={signIn.code}
            endsAt={signIn.codeEndsAt ?? undefined}
            page={
              signIn.link && (
                <Button size="sm" icon={ExternalLink} onClick={() => openSignIn(signIn.link!)}>
                  Open page
                </Button>
              )
            }
            quit={
              <Button size="sm" variant="ghost" className="text-muted-foreground" onClick={() => stopSignInOn(machine, signIn.id)}>
                Cancel
              </Button>
            }
          />
        </>
      ) : over && signIn.state !== 'done' ? (
        <Line words={signIn.state === 'timedOut' ? `The code expired. Your session waits for ${plan}.` : signIn.message || `Your session waits for ${plan}.`} alert={signIn.state === 'failed'}>
          {again}
        </Line>
      ) : (
        <Line words={`Getting a code from ${plan}…`} waits />
      )}
    </Box>
  )
}
