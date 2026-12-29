import type { AgentStatus, PlanLimit } from '@shared/nexus-kit/protocol/types'
import type { PlanApproval } from '@shared/contract'
import type { AgentAccess } from '@shared/rest/agents'
import { agentName } from '@/lib/format'
import { hasKey, throughNexus } from '@/lib/payers'
import { connected } from './goesOn'

// Who can pay for a model, as the picker's rail lists them: Nexus first, then each plan account the person connected.

export interface Account {
  /** `nexus`, `claude:` (the agent's own sign-in) or `claude:a_2`. */
  key: string
  /** The agent whose plan it is. Absent: Nexus, which runs models through any agent. */
  agent?: string
  /** The engine's id of the account. Empty: the agent's own sign-in. Undefined: the server lists no accounts. */
  id?: string
  /** "Nexus", "ana@acme.com", "Claude plan". */
  name: string
  /** Under the name: "Claude Max", "Acme budget". */
  about: string
  /** Tells it from another account of the same provider: "AC". */
  tag?: string
  /** New sessions start on it. */
  starts?: boolean
  limits: readonly PlanLimit[]
  /** The organization's own key, for a session whose plan pays again later. */
  ownKey?: true
  /** It pays for this session only until a time, which `about` says. */
  ends?: true
  /** Why nothing can be picked on it. */
  why?: string
}
/** A plan that the person could connect. */
export interface Offer {
  key: string
  agent: string
  /** "ChatGPT" */
  plan: string
  /** The engine can start its sign-in now. Else Settings says what to do. */
  signsIn: boolean
  /** The agent is not on this computer: its name, and its maker's command. */
  install?: { name: string; command: string }
  /** The account of this computer that is to be connected. Undefined: a new sign-in. */
  account?: string
}

/** What a server says of one agent there, by `resolveSessionStart`. */
export interface Runs {
  agent: string
  /** The ids that a start takes as `provider`. Empty: it does not say. */
  providers: readonly string[]
}

export const NEXUS = 'nexus'
const PLANS: Record<string, string> = { claude: 'Claude', codex: 'ChatGPT' }
const planProvider = (agent: string) => `subscription:${agent}:own`
export const providerOf = (account: Account) => (account.agent ? planProvider(account.agent) : NEXUS)
export const accountKey = (agent: string, id = '') => `${agent}:${id}`
/** Claude and ChatGPT first, then as the server lists them. */
const byName = (a: { agent: string }, b: { agent: string }) => rank(a.agent) - rank(b.agent)
const FIRST = Object.keys(PLANS)
const rank = (agent: string) => (FIRST.includes(agent) ? FIRST.indexOf(agent) : FIRST.length)

interface From {
  /** The agents that run in this place. */
  runs: readonly Runs[]
  /** The engine's own list. Undefined, or without an agent: it does not say. */
  statuses?: readonly AgentStatus[]
  /** What Gateway says of who may pay. Undefined: signed out, or not read yet. */
  access?: AgentAccess
  /** "Acme budget" */
  budget: string
  org: string
  signedIn: boolean
  /** On this computer: only here the engine's accounts work. */
  here: boolean
  /** In the cloud: the person's logins that run there, and the agents whose plans can be connected for it. */
  cloud?: { logins: readonly PlanApproval[]; offered: readonly string[] }
}

/** Whether Nexus, or the plan, can pay for `agent` in this place: as the server says, else as Gateway does. */
function pays({ runs, access, signedIn, here }: From, agent: string, route: 'gateway' | 'subscription'): boolean {
  // A server lists Nexus for each agent, also where the organization has no key to run it on.
  if (route === 'gateway' && hasKey(access, agent) === false) return false
  const providers = runs.find((one) => one.agent === agent)?.providers
  if (providers?.length) return providers.includes(route === 'gateway' ? NEXUS : planProvider(agent))
  // Gateway tells of plans on the person's own computer.
  if (route === 'subscription' && !here) return false
  // Without an account the person's own plans are all there is.
  if (!signedIn) return route === 'subscription' && !!PLANS[agent]
  const found = access?.agents.find((one) => one.agent === agent)?.routes.find((one) => one.route === route)
  return found ? found.available && (route === 'gateway' || access!.plansAllowed) : route === 'gateway'
}

/** The agents that run models on `account`. */
export const agentsOn = (from: From, account: Account): string[] => (account.agent ? [account.agent] : from.runs.filter(({ agent }) => pays(from, agent, 'gateway')).map(({ agent }) => agent))

export function accountsOf(from: From): Account[] {
  const { runs, statuses, access, budget, org, signedIn, here, cloud } = from
  const nexus: Account = { key: NEXUS, name: 'Nexus', about: signedIn ? budget : 'Needs an account', limits: [], why: signedIn ? undefined : 'Sign up to run agents on a provider key.' }
  const plans = [...runs].sort(byName).flatMap(({ agent }): Account[] => {
    const logins = here ? [] : (cloud?.logins.filter((one) => one.agent === agent) ?? [])
    if (logins.length) {
      const tags = tagsOf(logins.map(({ email }) => email ?? ''))
      const plan = `${planOf(agent, access)} plan`
      return logins.map((one, at) => ({ key: accountKey(agent, one.id), agent, id: one.id, name: one.email ?? plan, about: one.plan ?? plan, tag: tags[at], starts: at === 0, limits: [], why: access && !access.plansAllowed ? notAllowed(org) : undefined }))
    }
    const status = here ? statuses?.find((one) => one.agent === agent) : undefined
    // Without a list there is one entry: the agent's own sign-in, and only where its plan can pay.
    if (!status?.checkedAt) return pays(from, agent, 'subscription') ? [{ key: accountKey(agent), agent, name: `${planOf(agent, access, status)} plan`, about: `${agentName(agent)}’s own sign-in`, limits: [] }] : []
    if (!status.plan) return []
    const why = access && !access.plansAllowed ? notAllowed(org) : undefined
    const all = connected(status)
    const tags = tagsOf(all.map(({ email }) => email ?? ''))
    return all.map((one, at) => ({
      key: accountKey(agent, one.id),
      agent,
      id: one.id,
      name: one.email ?? (one.state === 'apiKey' ? 'Your own API key' : `${status.plan} plan`),
      about: one.state === 'apiKey' ? `Through ${agentName(agent)}` : (one.plan ?? `${status.plan} plan`),
      tag: tags[at],
      starts: one.starts,
      limits: one.limits ?? [],
      why,
    }))
  })
  return [nexus, ...plans]
}

const notAllowed = (org: string) => `Personal plans are off for ${org || 'your organization'}.`
const planOf = (agent: string, access?: AgentAccess, status?: AgentStatus) => status?.plan ?? PLANS[agent] ?? (access?.agents.find((one) => one.agent === agent)?.routes.find(({ route }) => route === 'subscription')?.plan || agentName(agent))

const installOf = (status: AgentStatus | undefined) => (status?.install.state === 'missing' && status.install.command ? { install: { name: status.name, command: status.install.command } } : undefined)
/** The agents without a plan of their own that this computer could have, such as OpenCode. */
export const missingOf = ({ statuses = [], here }: Pick<From, 'statuses' | 'here'>): Offer[] =>
  here ? statuses.flatMap((status) => (!status.plan && !PLANS[status.agent] && installOf(status) ? [{ key: `connect:${status.agent}`, agent: status.agent, plan: status.name, signsIn: false, ...installOf(status) }] : [])) : []

/** The plans that are not connected for this place. `connecting`: one stays until its approval is over. An organization that allows none offers none. */
export function offersOf(from: From, accounts: readonly Account[], connecting: readonly string[] = []): Offer[] {
  const { statuses = [], access, here, cloud } = from
  if ((!here && !cloud) || (access && !access.plansAllowed)) return []
  const known = statuses.filter(({ plan }) => plan).map(({ agent }) => agent)
  const names = [...new Set([...Object.keys(PLANS), ...known])].map((agent) => ({ agent })).sort(byName)
  return names
    .filter(({ agent }) => (here || cloud!.offered.includes(agent)) && (connecting.includes(agent) || !accounts.some((one) => one.agent === agent)))
    .map(({ agent }) => {
      const status = statuses.find((one) => one.agent === agent)
      const known = status?.accounts?.filter(({ state }) => state === 'signedIn') ?? []
      const mine = known.find(({ starts }) => starts) ?? known[0]
      return { key: `connect:${agent}`, agent, plan: planOf(agent, access, status), signsIn: status?.install.state === 'installed' && !!status.can?.includes('signIn'), ...(mine && { account: mine.id }), ...installOf(status) }
    })
}

/** Two letters or digits for each of a provider's accounts, by the first thing in which all of them differ. One needs none. */
export function tagsOf(emails: readonly string[]): (string | undefined)[] {
  if (emails.length < 2) return emails.map(() => undefined)
  const [locals, domains] = [0, 1].map((at) => emails.map((email) => email.toLowerCase().split('@')[at] ?? '')) as [string[], string[]]
  let same = 0
  while (locals.every((one) => one[same] !== undefined && one[same] === locals[0]![same])) same++
  for (const parts of [domains, locals, locals.map((one) => one.slice(same))]) {
    const tags = parts.map((one) => one.replace(/[^\p{L}\p{N}]/gu, '').slice(0, 2).toUpperCase())
    if (tags.every(Boolean) && new Set(tags).size === tags.length) return tags
  }
  return emails.map((_, at) => String(at + 1))
}

/** The account that pays now, by its key. `provider`: as a start or a session has it. */
export function keyOf(accounts: readonly Account[], agent: string | null | undefined, provider: string | null | undefined, account?: string | null): string {
  if (provider === NEXUS || !agent || (provider && !provider.startsWith('subscription'))) return NEXUS
  const own = accounts.filter((one) => one.agent === agent)
  const found = account == null ? (own.find(({ starts }) => starts) ?? own[0]) : own.find(({ id = '' }) => id === account)
  return found?.key ?? accountKey(agent, account ?? '')
}

/** Why an open session cannot go to `runs` on `to`. `moves`: its agent can change accounts then, as the server says.
 *  `ownKey`: it can go between its plan and the organization's key. `refuses`: the rule for another agent. */
export function staysOn(session: { agent: string; current: string; moves: boolean; ownKey?: boolean }, to: Account, runs: string, nameOf: (agent: string) => string, refuses?: (agent: string) => string | undefined): string | undefined {
  if (runs !== session.agent) return refuses?.(runs)
  if (to.key === session.current || session.ownKey) return undefined
  if (session.current === NEXUS) return `This session runs on ${throughNexus(session.agent)}. Start a new one to use this plan.`
  if (!to.agent) return `This session runs on your plan. Start a new one to use ${throughNexus(session.agent)}.`
  return session.moves ? undefined : `${nameOf(runs)} keeps one account for the whole session. Start a new one to use this account.`
}
