import { useEffect } from 'react'
import type { AgentSignIn, AgentStatus } from '@shared/nexus-kit/protocol/types'
import type { PlanApproval, PlanDelivery, PlansView } from '@shared/contract'
import { keepsLogins } from '@shared/planLogins'
import { call, platform } from '@/services/platform'
import { goesWithout, useStanding } from './account'
import { continueSignIn, lookAtAgents, signInAgent, useAgents } from './agents'
import { lookAtPlans, offerCloud, offeredCloud, useKept } from './cloudPlans'
import { failed } from './notices'
import { scopedStore } from './scope'

// The person's own subscriptions, by maker. Connected: this plan runs their sessions, in the cloud too. A sign-in that
// is only on this computer is not connected. Connecting is the agent's own sign-in here (when there is none), and then an
// approval for other machines, which the host runs (src/host/plans). Without a Nexus account there is no cloud, so the
// sign-in here is all of it. The page never sees a token.

export interface PlanAccount {
  /** The engine's id. Empty: the agent's own sign-in. Of one that is not signed in on this computer: `c_…`. */
  id: string
  email?: string
  /** "Claude Max" */
  plan?: string
  connected: boolean
  /** It was connected, and its maker ended that: the person connects it again. */
  ended?: boolean
  /** Nexus still keeps its login, and lets no cloud session use it now: it can only be disconnected. */
  off?: true
  /** New sessions start on it. */
  starts: boolean
}
/** A plan that is being connected, or did not get there. */
export interface Connecting {
  id: string
  /** Its account, once it is known: a new try goes on with it. */
  account?: string
  state: 'starting' | 'waiting' | 'reading' | 'failed'
  link?: string
  /** The person types it on the maker's page. */
  code?: string
  codeEndsAt?: string
  /** The page may show a code that the person gives back. */
  takesCode?: boolean
  /** Nexus cannot ask the maker on this computer. The person copies what `why` says, then `takeCopiedPlan`. */
  byCopy?: boolean
  why?: string
  /** It failed only because nobody came in time. */
  late?: boolean
}
export interface PlanMaker {
  /** As in a session's `agent`. */
  agent: string
  /** "ChatGPT" */
  plan: string
  /** "Codex" */
  name: string
  /** The agent is not on this computer, and this gets it. */
  install?: string
  missing: boolean
  /** It is here and does not answer: why. */
  problem?: string
  /** Nexus can start its sign-in. */
  signsIn: boolean
  adds: boolean
  /** The organization allows no personal plans. */
  forbidden?: boolean
  /** The server lets no cloud session run on it now, so signing in on this computer is all of it. */
  onlyHere?: true
  /** This app keeps its login, and gives it to each cloud session that begins to work. */
  staysHere?: true
  /** Nobody keeps its login: each cloud machine asks for a code of its own. */
  asksAgain?: boolean
  /** Known here, connected or not. */
  accounts: PlanAccount[]
  connecting?: Connecting
}

/** `was`: the sign-ins that the person is done with. `then`: the ones that an approval follows. */
const useRuns = scopedStore<{ was: Record<string, string | undefined>; then: Record<string, true | undefined> }>(() => ({ was: {}, then: {} }))

const FAILED: Record<string, string> = { noPlan: 'This account has no plan that works here.', duplicate: 'This account is already connected.', timedOut: "The sign-in wasn't finished. Try again.", failed: "Couldn't connect. Try again." }
const signingIn = (one: AgentSignIn, approvalFollows: boolean): Connecting | undefined => {
  // Between the sign-in and the approval.
  if (one.state === 'done' && approvalFollows) return { id: one.id, state: 'starting' }
  const why = FAILED[one.state]
  if (!why && !['starting', 'waiting', 'reading'].includes(one.state)) return undefined
  return {
    id: one.id,
    state: why ? 'failed' : (one.state as Connecting['state']),
    link: one.link ?? undefined,
    code: one.code ?? undefined,
    codeEndsAt: one.codeEndsAt ?? undefined,
    takesCode: one.takesCode,
    why: why && (one.message || why),
    late: one.state === 'timedOut',
  }
}
const sameEmail = (a?: string | null, b?: string | null) => !!a && a.toLowerCase() === b?.toLowerCase()

const endedOf = (one: Pick<PlanApproval, 'idle'> | undefined) => one?.idle === 'ended' && { ended: true }

/** The makers, from what this computer's engine sees and what the host keeps. Undefined: one of them did not look yet. */
export function makersOf(statuses: readonly AgentStatus[] | undefined, view: PlansView | undefined, { was = {}, then = {} }: Partial<ReturnType<typeof useRuns.getState>> = {}, without = false): PlanMaker[] | undefined {
  const known = statuses?.filter(({ plan }) => plan)
  if (!view || view.reading || !known?.length || known.some(({ checkedAt }) => !checkedAt)) return undefined
  return known.map(({ agent, plan, name, install, can, accounts = [], signIn }) => {
    const approvals = view.approvals.filter((one) => one.agent === agent)
    const onlyHere = view.offers[agent] === 'off'
    const stateOf = (approval: PlanApproval | undefined) => (onlyHere ? approval && approval.kept !== 'nowhere' && { off: true as const } : endedOf(approval))
    const shown = new Set<string>()
    const here: PlanAccount[] = []
    for (const one of accounts) {
      if (one.state !== 'signedIn') continue
      // By the account, not by its place: somebody else may have signed in there since.
      const approval = approvals.find(({ account, email }) => (email && one.email ? sameEmail(email, one.email) : account === one.id))
      if (approval) shown.add(approval.id)
      const connected = without || onlyHere || (!!approval && !approval.idle)
      const now: PlanAccount = { id: one.id, email: one.email ?? undefined, plan: one.plan ?? undefined, connected, starts: !!one.starts, ...stateOf(approval) }
      // The same account twice is one: the one that is used stays.
      const twin = here.findIndex(({ email }) => sameEmail(email, now.email))
      if (twin < 0) here.push(now)
      else here[twin] = { ...(now.starts ? now : here[twin]!), connected: now.connected || here[twin]!.connected }
    }
    // Connected, and not signed in on this computer any more. One that asks for a code on each machine is known only while it is.
    for (const one of approvals) if (!shown.has(one.id) && one.kept !== 'nowhere') here.push({ id: one.id, email: one.email, plan: one.plan, connected: !one.idle && !onlyHere, starts: false, ...stateOf(one) })
    const approving = view.approving.find((one) => one.agent === agent)
    return {
      agent,
      plan: plan!,
      name,
      missing: install.state === 'missing',
      install: install.command || undefined,
      ...(install.problem && { problem: install.problem }),
      signsIn: !!can?.includes('signIn'),
      adds: !!can?.includes('addAccount'),
      accounts: here,
      ...(view.offers[agent] === 'organization' && { forbidden: true }),
      ...(onlyHere && { onlyHere: true as const }),
      ...(agent === 'claude' && view.offers[agent] === 'on' && { staysHere: true as const }),
      ...(agent === 'codex' && !view.offers[agent] && { asksAgain: true }),
      connecting: approving ? approving : signIn && signIn.id !== was[agent] ? signingIn(signIn, !!then[signIn.id]) : undefined,
    }
  })
}

/** In a browser there is no computer to look at: only what the server keeps, and what it takes. Where it takes none, there is nothing to connect. */
export const elsewhere = (view: PlansView | undefined) => [['claude', 'Claude Code', 'Claude'], ['codex', 'Codex', 'ChatGPT']].map(([agent, name, plan]) => ({ agent, name, plan, checkedAt: '-', ...(keepsLogins(view?.offers[agent!]) ? { install: { state: 'installed' }, can: ['signIn', 'addAccount'] } : { install: { state: 'missing' } }) }) as unknown as AgentStatus)

export function usePlans(): PlanMaker[] | undefined {
  const seen = useAgents((s) => s.agents)
  const view = useKept((s) => s.view)
  const statuses = platform().has.localEngine ? seen : elsewhere(view)
  const runs = useRuns()
  const without = useStanding() === 'none'
  useEffect(lookAtPlans, [])
  return makersOf(statuses, view, runs, without)
}

/** The session is open or works (`woke`: its machine just came back), so its machine must have the plan. */
export const givePlan = (session: string, woke = false) => void call('plans.give', { session, woke }).catch(() => {})
export function useDelivery(session: string | undefined): PlanDelivery | undefined {
  useEffect(lookAtPlans, [])
  return useKept((s) => (session ? s.view?.machines?.[session] : undefined))
}

/** No cloud session can run on this agent's plan: nothing follows the sign-in on this computer. */
const onlyHere = (agent: string) => goesWithout() || useKept.getState().view?.offers[agent] === 'off'
const statusOf = (agent: string) => useAgents.getState().agents?.find((one) => one.agent === agent)

async function approve(asked: { agent: string; account: string; email?: string; plan?: string; renews?: boolean; after?: string }): Promise<boolean> {
  lookAtPlans()
  try {
    await call('plans.approve', asked)
    return true
  } catch (error) {
    failed("Couldn't connect the plan")(error)
    return false
  }
}

/** Connects a plan of `agent`, and answers whether that began: `usePlans` says how it goes. `account`: one that is known here. Without it, a new one. `renews`: its page is open already. */
export async function connectPlan(agent: string, { account, renews }: { account?: string; renews?: boolean } = {}): Promise<boolean> {
  const status = statusOf(agent)
  // Signed in here is all there is.
  if (onlyHere(agent) && status?.accounts?.some(({ id, state }) => id === account && state === 'signedIn')) return false
  cancelPlan(agent)
  // Its news say how the sign-in goes.
  lookAtAgents()
  // The website has no sign-in of the agent's own: the approval is all of it.
  if (!platform().has.localEngine) return approve({ agent, account: account ?? '', renews })
  if (account !== undefined) {
    const one = status?.accounts?.find(({ id, state }) => id === account && state === 'signedIn')
    const kept = useKept.getState().view?.approvals.find(({ id }) => id === account)
    if (one) return approve({ agent, account, email: one.email ?? undefined, plan: one.plan ?? undefined, renews })
    if (kept) return approve({ agent, account: kept.account ?? '', email: kept.email, plan: kept.plan, renews })
  }
  const own = status?.accounts?.find(({ id }) => id === '')
  // The first account of an agent is its own sign-in.
  const to = account ?? (own && own.state !== 'signedIn' ? '' : undefined)
  return signInAgent(agent, { ...(renews && { renews }), ...(to === undefined ? { new: true } : to && { account: to }), ...(status?.can?.includes('deviceCode') && { mode: 'deviceCode' }) })
}
/** Stops it, or takes what went wrong away. */
export function cancelPlan(agent: string) {
  const signIn = statusOf(agent)?.signIn
  if (signIn && ['starting', 'waiting', 'reading'].includes(signIn.state)) void continueSignIn(signIn.id, { kind: 'cancel' })
  useRuns.setState(({ was }) => ({ was: { ...was, [agent]: signIn?.id } }))
  if (useKept.getState().view?.approving.some((one) => one.agent === agent)) void call('plans.cancel', { agent }).catch(() => {})
}
export const sendPlanCode = (connecting: string, code: string) => void continueSignIn(connecting, { kind: 'code', code })
/** The website: what the person pasted, which stays in this browser. Undefined: main reads the clipboard. */
export const pastePlan = () => platform().pastePlan
/** The person copied what `byCopy` asks for. The page does not read it. */
export const takeCopiedPlan = () => void call('plans.takeCopied').catch(failed("Couldn't read your clipboard"))

/** The plan does not run cloud sessions any more. The sign-in on this computer stays. */
export async function disconnectPlan(agent: string, account: string): Promise<void> {
  offeredCloud(agent)
  const email = statusOf(agent)?.accounts?.find(({ id }) => id === account)?.email
  const gone = useKept.getState().view?.approvals.filter((one) => one.agent === agent && (one.id === account || (one.email && email ? sameEmail(one.email, email) : one.account === account))) ?? []
  try {
    for (const { id } of gone) await call('plans.forget', { id })
  } catch (error) {
    failed("Couldn't disconnect the plan")(error)
  }
}

// A sign-in that ended well while this window watched: the approval follows at once.
useAgents.subscribe(({ agents }, { agents: before }) => {
  if (goesWithout()) return offerCloud(agents?.filter(({ plan, accounts }) => plan && accounts?.some(({ state }) => state === 'signedIn')).map(({ agent }) => agent) ?? [])
  for (const { agent, signIn, accounts } of agents ?? []) {
    // Without the yes for this device the server would refuse it. The page says so, with the way there.
    if (onlyHere(agent) || useKept.getState().view?.confirm) continue
    const last = before?.find((one) => one.agent === agent)?.signIn
    if (signIn?.state !== 'done' || last?.id !== signIn.id || last.state === 'done' || useRuns.getState().was[agent] === signIn.id) continue
    const account = signIn.account ?? ''
    const one = accounts?.find(({ id }) => id === account)
    const asked = { agent, account, email: one?.email ?? undefined, plan: one?.plan ?? undefined, after: signIn.id }
    const over = () => useRuns.setState(({ then }) => ({ then: { ...then, [signIn.id]: undefined } }))
    useRuns.setState(({ then }) => ({ then: { ...then, [signIn.id]: true } }))
    void approve(asked).then(over)
  }
})
