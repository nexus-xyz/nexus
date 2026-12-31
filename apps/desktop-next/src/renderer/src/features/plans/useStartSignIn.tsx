import { type ReactNode, useEffect, useState } from 'react'
import { useMachine, useMachines } from '@/features/cloud-machines'
import { lookAtAgents } from '@/models/agents'
import { useAllowDevice } from '@/models/allowDevice'
import { useKept } from '@/models/cloudPlans'
import { navigate } from '@/models/navigation'
import { failed } from '@/models/notices'
import { givePlan, usePlans, useDelivery } from '@/models/plans'
import { useSessionRow } from '@/models/sessions'
import { call } from '@/services/platform'
import { Button } from '@/ui'
import { ConnectingPlan, Line } from './ConnectingPlan'
import { ByCode } from './MachinePlan'
import { useConnecting } from './useConnecting'

export interface StartSignIn {
  title: string
  body?: ReactNode
  button?: ReactNode
}
const PLANS: Record<string, string> = { claude: 'Claude', codex: 'ChatGPT' }
/** What someone else sees who may only watch the session. */
export const waitsForOwner = (agent: string | undefined) => `This session starts once its owner signs in${PLANS[agent ?? ''] ? ` to ${PLANS[agent!]}` : ''}`
const press = (label: string, run: () => void) => (
  <Button size="sm" variant="primary" onClick={run}>
    {label}
  </Button>
)

/**
 * The sign-in that a cloud session waits for before its agent starts: what to say, and the one button. The session goes on
 * by itself once the login reaches its machine, whichever device it came from. ChatGPT signs in on the machine, with a
 * code. Claude's login stays with this app, which gives it to the machine (./watch.ts).
 */
export function useStartSignIn(session: string, agent: string | undefined, summary: string): StartSignIn {
  const claude = useClaude(session, agent === 'claude')
  const chatGpt = useChatGpt(session)
  const plan = PLANS[agent ?? '']
  // A maker that this app does not know yet: the words of the server, and where the plans are.
  if (!plan) return { title: summary, button: press('Sign in', () => navigate('settings', { section: 'agents' })) }
  return { title: `Sign in to ${plan} to start this session`, ...(agent === 'claude' ? claude : chatGpt) }
}

function useChatGpt(session: string): Partial<StartSignIn> {
  const [asked, setAsked] = useState(false)
  useMachines()
  const known = useMachine(session)
  const where = useSessionRow(session)?.where
  const machine = known?.id ?? (where?.kind === 'cloud' ? where.machine : undefined) ?? undefined
  const asleep = !!known && known.state !== 'ready'
  const start = () => {
    setAsked(true)
    if (known?.state === 'sleeping') void call('cloud.wake', { machine: known.id }).catch(failed("Couldn't wake the machine"))
  }
  if (!asked) return { button: press('Sign in', start) }
  return { body: machine && !asleep ? <ByCode key={machine} machine={machine} agent="codex" plan="ChatGPT" bare /> : <Line words={asleep ? 'Waking the machine…' : 'Getting a code from ChatGPT…'} waits /> }
}

function useClaude(session: string, on: boolean): Partial<StartSignIn> {
  // The desktop app asks this computer for its agents only while something shows them.
  useEffect(() => {
    if (on) lookAtAgents()
  }, [on])
  const makers = usePlans()
  const maker = makers?.find((one) => one.agent === 'claude')
  const connects = useConnecting(makers)
  const allow = useAllowDevice()
  const has = useKept(({ view }) => !!view?.approvals.some(({ agent, kept, idle }) => agent === 'claude' && kept === 'computer' && !idle))
  const now = useDelivery(session)
  const asks = on && has && !allow && !now
  useEffect(() => {
    if (asks) givePlan(session)
  }, [asks, session])
  if (allow) return { title: 'Allow this device in Nexus to start this session', button: press('Open Nexus', allow) }
  if (maker && connects.agent === 'claude') return { body: <ConnectingPlan maker={maker} account={connects.account} close={connects.close} /> }
  if (has) {
    // It has the login. Only what went wrong is for the person.
    if (now?.state !== 'failed' && now?.state !== 'missing') return { title: 'Starting on your Claude plan', body: <Line words="Signing in…" waits /> }
    const words = now.state === 'failed' ? (now.why ?? "Your Claude plan didn't reach this cloud machine.") : 'Open Nexus where you started the session, or try again.'
    return { title: 'This session waits for your Claude plan', body: <Line words={words} alert={now.state === 'failed'} />, button: press('Try again', () => givePlan(session)) }
  }
  const account = maker?.accounts.find(({ starts }) => starts) ?? maker?.accounts[0]
  // Claude Code is not on this computer, its sign-in is a command, or nobody told about it yet: the settings say how.
  const here = maker && !maker.missing && maker.signsIn && !maker.forbidden && !maker.onlyHere ? maker : undefined
  return { button: press('Sign in', () => (here ? connects.connect(here, account?.id) : navigate('settings', { section: 'agents' }))) }
}
