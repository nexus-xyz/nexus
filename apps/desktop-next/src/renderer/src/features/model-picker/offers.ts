import { useQueries, useQuery } from '@tanstack/react-query'
import type { Choice, Place } from '@shared/nexus-kit/protocol/types'
import { resetsSoon } from '@shared/view-models'
import { planOf } from '@/lib/format'
import { useAccess } from '@/models/access'
import { useAgents } from '@/models/agents'
import type { SessionLogin } from '@shared/rest/sessionLogin'
import { useCloudPlans, useKept } from '@/models/cloudPlans'
import { OWN, useOwnAgents } from '@/models/ownAgents'
import type { OwnKey } from '@/models/ownKey'
import { usePlans } from '@/models/plans'
import { projectOrNone } from '@/models/sessions/place'
import { core, type CoreServerName, now } from '@/services/core'
import { call, platform } from '@/services/platform'
import { type Account, accountKey, accountsOf, agentsOn, keyOf, missingOf, NEXUS, offersOf, providerOf } from './accounts'
import { loginsOf, movesSessions } from './goesOn'
import type { Models } from './rows'

/** The programs of this computer that the person approved as agents: a place of their own beside the accounts. */
const MINE: Account = { key: 'own', agent: OWN, name: 'Your own agents', about: 'Programs on this computer', limits: [] }

/** Where the session runs or will run: another place has other agents, and other accounts work there. */
export interface PickerPlace {
  server: CoreServerName
  /** Empty: none. */
  project: string
  where?: Place | null
}
interface From {
  at: PickerPlace | undefined
  agent: string | null | undefined
  provider: string | null | undefined
  account?: string | null
  session?: boolean
  login?: SessionLogin
  ownKey?: OwnKey
  nexusCan?: boolean
  creditsUntil?: string
  choices: { agent: readonly Choice[]; model: readonly Choice[] } | undefined
  /** The account whose models show. */
  view: string | undefined
  /** False: only what is known already. Nothing is asked for a closed picker. */
  open: boolean
}

/** "Until 3:40 PM", "Until tomorrow at 9:00 AM" */
const untilReset = (at: string) => `Until ${resetsSoon(Date.parse(at), now()).replace(/^at /, '')}`

interface Answer {
  providers: string[]
  /** Who would pay when nobody is named. `models` are what the agent runs then. */
  payer: string | null
  models: Choice[]
}
const FRESH = 60_000
const asks = ({ server, project, where }: PickerPlace, agent: string, provider?: string) => ({
  queryKey: ['offers', server, project, where?.kind, agent, provider],
  staleTime: FRESH,
  retry: false,
  queryFn: async (): Promise<Answer> => {
    // A start names no machine of the cloud: it gets a new one.
    const { start, choices } = await core(server).call('resolveSessionStart', { project: projectOrNone(project), text: '', where: where?.kind === 'cloud' ? { kind: 'cloud' } : where, agent, provider })
    return { providers: choices.provider.map(({ value }) => value), payer: start.provider.value ?? null, models: choices.model }
  },
})

/** Who can pay here and what each of them runs, as the servers say it. */
export function useOffers({ at, agent, provider, account, session, login, ownKey, nexusCan, creditsUntil, choices, view, open }: From) {
  const access = useAccess()
  const { signedIn, personal, orgName } = access
  const here = at?.server === 'local' && at.where?.kind !== 'cloud' && platform().has.localEngine
  const statuses = useAgents((s) => s.agents)
  const mine = useOwnAgents(open && here && !session).data?.agents ?? []
  const cloud = useCloudPlans()
  const kept = useKept((s) => s.view?.approvals)
  const connecting = usePlans()?.flatMap((one) => (one.connecting ? [one.agent] : []))
  const rules = useQuery({ queryKey: ['agents-access'], queryFn: () => call('agents.access'), enabled: signedIn, retry: false }).data
  // A picker with no list of agents keeps its own.
  const agents = choices?.agent.length ? choices.agent.map(({ value }) => value) : agent && agent !== OWN ? [agent] : []
  const answers = useQueries({ queries: agents.map((one) => ({ ...asks(at ?? { server: 'cloud', project: '' }, one), enabled: open && !!at })) })
  const answerOf = (one: string) => answers[agents.indexOf(one)]?.data
  const from = {
    runs: agents.map((one) => ({ agent: one, providers: answerOf(one)?.providers ?? [] })),
    statuses,
    access: rules,
    budget: personal || !orgName ? 'Your Nexus budget' : `${orgName} budget`,
    org: personal ? '' : orgName,
    signedIn,
    here,
    // A machine that is on already belongs to its first session, and so does its login.
    // An open session has the login that it started with, and is offered no other one unless the server lets it change.
    cloud: at?.server !== 'cloud' || at.where?.kind !== 'cloud' ? undefined : session ? login && { offered: [], logins: loginsOf(kept ?? [], agent, login) } : at.where.machine ? undefined : cloud,
  }
  const all = accountsOf(from)
  const paid = ownKey ? all.map((one) => (one.key === NEXUS ? { ...one, name: ownKey.name.replace(/^y/, 'Y'), about: ownKey.until ? untilReset(ownKey.until) : 'Until your plan resets', ownKey: true as const } : one)) : nexusCan ? all.map((one) => (one.key === NEXUS ? { ...one, name: 'Nexus credits' } : one)) : all
  // What the server left open is the agent's usual payer on this computer. In the cloud that is Nexus.
  const usual = provider ?? (agent && (answerOf(agent)?.payer ?? (here && (!signedIn || rules?.agents.find((one) => one.agent === agent)?.route === 'subscription') ? 'subscription' : NEXUS)))
  const current = agent === OWN ? MINE.key : login && agent ? accountKey(agent, login.id) : keyOf(paid, agent, usual, account)
  const payers = creditsUntil ? paid.map((one) => (one.key === current ? { ...one, name: one.key === NEXUS ? 'Nexus credits' : `${planOf(one.agent)} usage credits`, about: untilReset(creditsUntil), limits: [], ends: true as const } : one)) : paid
  const accounts = mine.length ? [...payers, MINE] : payers
  const viewed = accounts.find(({ key }) => key === (view ?? current))

  // OpenCode runs other models when another one pays: then the list of the one on screen is read for itself.
  const others = viewed && viewed !== MINE && open && at ? agentsOn(from, viewed).filter((one) => answerOf(one) && answerOf(one)!.payer !== null && answerOf(one)!.payer !== providerOf(viewed) && answerOf(one)!.providers.includes(providerOf(viewed))) : []
  const exact = useQueries({ queries: others.map((one) => asks(at!, one, providerOf(viewed!))) })

  const modelsOn = (one: Account, runs: string): readonly Choice[] | undefined => {
    if (runs === agent && one.key === current && choices) return choices.model
    const own = one === viewed ? exact[others.indexOf(runs)]?.data : undefined
    return (own ?? answerOf(runs))?.models ?? (runs === agent ? choices?.model : undefined)
  }
  const offers = payers.flatMap((one) => agentsOn(from, one).map((runs): Models => ({ account: one, agent: runs, models: modelsOn(one, runs) })))
  if (mine.length) offers.push({ account: MINE, agent: OWN, models: mine.map(({ id, name }) => ({ value: id, name })), whys: Object.fromEntries(mine.map(({ id, problem }) => [id, problem ?? undefined])) })
  /** The payer as a start names it, where the server listed it. */
  const named = (one: Account, runs: string) => (answerOf(runs)?.providers.includes(providerOf(one)) ? providerOf(one) : undefined)
  /** An open session of the agent can go on with another account: as this computer's engine says, or the server of its login. */
  const moves = here ? movesSessions(statuses?.find((one) => one.agent === agent)) : !!login?.canChange
  return { accounts, moves, named, connect: [...offersOf(from, paid, connecting), ...missingOf(from)], current, offers, reading: open && (!choices || answers.some(({ isLoading }) => isLoading)) }
}
