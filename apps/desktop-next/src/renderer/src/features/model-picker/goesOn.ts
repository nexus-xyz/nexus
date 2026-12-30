import type { AgentAccount, AgentStatus, PlanLimit } from '@shared/nexus-kit/protocol/types'
import type { PlanApproval } from '@shared/contract'
import type { SessionLogin } from '@shared/rest/sessionLogin'
import { type LimitLeft, modelLimit, planLimits, tightest } from '@/lib/limits'

// What is left of an account, and where a session goes on after it. Each open session needs this. Who can pay for what
// (accounts.ts) comes with the open picker.

/** Signed-in accounts, one for each email. Of two with one email, the one that new sessions start on stays. */
export function connected({ accounts = [] }: AgentStatus): AgentAccount[] {
  const kept: AgentAccount[] = []
  for (const one of accounts) {
    if (one.state !== 'signedIn' && one.state !== 'apiKey') continue
    const at = one.email ? kept.findIndex(({ email }) => email?.toLowerCase() === one.email!.toLowerCase()) : -1
    if (at < 0) kept.push(one)
    else if (one.starts) kept[at] = one
  }
  return kept
}

export interface Left {
  text: string
  /** Little is left, or nothing. */
  low?: boolean
  spent?: boolean
}
const WINDOWS: Record<string, string> = { '5 hours': 'used in this 5-hour window', Week: 'used this week' }

/** How much of a plan is used, in words, by the limit that ends it first. `limits` of single models do not count. Undefined: nobody says. */
export function leftOf(limits: readonly PlanLimit[], now: number): Left | undefined {
  const next = tightest(planLimits(limits, now))
  if (!next) return undefined
  if (!next.left) return { text: usedUp(next), low: true, spent: true }
  return { text: `${next.used}% ${WINDOWS[next.name] ?? `used of ${next.name}`}${next.resets ? `, resets ${next.resets}` : ''}`, low: next.low }
}
const usedUp = ({ resets }: LimitLeft) => (resets ? `Used up until ${resets}` : 'Used up')

/** Why one model has nothing left while its plan has. */
export function modelSpent(limits: readonly PlanLimit[], model: { id: string; name: string }, now: number): string | undefined {
  const own = modelLimit(limits, model, now)
  return own && !own.left ? usedUp(own) : undefined
}

/** The logins that an open cloud session of `agent` shows: its own, and the person's others when it can change. */
export function loginsOf(approvals: readonly PlanApproval[], agent: string | null | undefined, { id, canChange }: SessionLogin): PlanApproval[] {
  // This app gives it the Claude plan. With two accounts nobody can say here which one.
  if (id === 'device') {
    const here = approvals.filter((one) => one.agent === agent && one.kept === 'computer')
    return [{ agent: agent ?? '', kept: 'computer', plan: 'Claude plan', ...(here.length === 1 && here[0]), id }]
  }
  const mine = approvals.filter((one) => one.agent === agent && one.kept === 'server')
  const shown = mine.filter((one) => one.id === id || (canChange && !one.idle))
  return mine.some((one) => one.id === id) ? shown : [{ id, agent: agent ?? '', kept: 'server', plan: 'No longer connected' }, ...shown]
}

export const movesSessions = (status: AgentStatus | undefined) => !!status?.can?.includes('moveSession')

/** What the switch near a limit does to the account of a pick. Undefined: nothing moves, or nobody knows. `stays`: the
 *  engine keeps a session on the account that its start named. `usual`: nobody picks it, it is where new sessions start.
 *  As `rotate.rs` has it: a skipped account takes sessions only while new ones start on it. */
export function nearLimit(status: AgentStatus | undefined, account: string | undefined, open?: boolean, { stays, usual }: { stays?: boolean; usual?: boolean } = {}): string | undefined {
  if (!status?.switchesAccounts || !status.accounts?.some((one) => one.id !== account && one.state === 'signedIn' && (!one.skipped || one.starts))) return undefined
  // An open session that is on it already can be one that was started on a picked account: another device may have.
  if (stays && !!open === !!usual) return undefined
  // Only an agent whose open sessions can move is moved.
  if (!movesSessions(status)) return open ? undefined : 'Near a limit, new sessions start on another account'
  return open ? 'Near a limit, this session moves to another account' : 'Near a limit, sessions move to another account'
}

/** A plan account that an open session can go on with. */
export interface Next {
  id: string
  name: string
  /** What is left of it, if anybody says. */
  left?: string
}

/** Where a session goes on when the account it runs on is used up: the agent's other plans with something left, the most
 *  first. An API key is not among them: it costs money, and only the person decides that, in the picker. */
export function nextAccounts(status: AgentStatus | undefined, current: string, model: string | null | undefined, now: number): Next[] {
  if (!movesSessions(status)) return []
  const same = status!.accounts?.find(({ id }) => id === current)?.email?.toLowerCase()
  const used = (one: AgentAccount) => Math.max(0, ...(one.limits ?? []).filter(({ models }) => !models?.length).map(({ usedPercent }) => usedPercent))
  return connected(status!)
    .filter((one) => one.state === 'signedIn' && one.id !== current && !(same && one.email?.toLowerCase() === same))
    .filter(({ limits = [] }) => !leftOf(limits, now)?.spent && !(model && modelSpent(limits, { id: model, name: model }, now)))
    .sort((a, b) => used(a) - used(b))
    .map((one) => ({ id: one.id, name: one.email ?? `${status!.plan} plan`, left: leftOf(one.limits ?? [], now)?.text }))
}
