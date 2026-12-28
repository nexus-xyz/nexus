import { useEffect, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import type { PlansView } from '@shared/contract'
import type { AgentAccess } from '@shared/rest/agents'
import { useLocalReady } from '@/models/connection'
import { cloudOf, usePlansView } from '@/models/cloudPlans'
import type { CoreServerName } from '@/services/core'
import { scopedStore } from '@/models/scope'
import { savedStarts } from '@/models/sessions/saved'
import { noRepository } from '@/models/sessions/starting'
import { askUsual } from '@/models/sessions/usual'
import { call } from '@/services/platform'
import { type Intent, wishOf } from './start'

// What a new session starts with, and who pays for it. Only New session and a start load it.

/**
 * Who pays for a start in the cloud, as the tray shows it and as the send takes it. `connect`: a plan that is not connected. `other`:
 * one was picked and is gone, and there are others. `off`: the person's plan was to pay, and no cloud session can use it
 * now. `untaken`: the server takes no plans for this agent. `reading`: not known yet. `unknown`: nobody can say.
 */
export type Pay = { kind: 'nexus'; untaken?: true } | { kind: 'plan'; login: string } | { kind: 'connect'; other?: true } | { kind: 'off' | 'reading' | 'unknown' }
/** `view`: what the host said of the plans. `plan`: the login that was picked, null for Nexus. */
export function payOf(agent: string | null | undefined, view: PlansView | undefined, access: AgentAccess | undefined, plan: string | null | undefined): Pay {
  const { logins, offered } = cloudOf(view)
  const taken = !!agent && !!access?.plansAllowed && offered.includes(agent)
  const nexus: Pay = { kind: 'nexus', ...(!taken && { untaken: true }) }
  if (!agent || plan === null) return nexus
  const usual = access?.agents.find((one) => one.agent === agent)?.route === 'subscription'
  if (access && !plan && !usual) return nexus
  const had = !!view?.approvals.some((one) => one.agent === agent)
  if (!view || view.reading) return { kind: 'reading' }
  if (view.unread || view.signInAgain || (!access && (had || offered.length > 0))) return { kind: 'unknown' }
  // Nobody who never connected a plan is asked about one that cannot be used.
  if (!taken) return plan || (usual && had) ? { kind: 'off' } : nexus
  const mine = logins.filter((one) => one.agent === agent)
  // One that was picked and is gone is not another one.
  const login = plan === undefined ? mine[0] : mine.find(({ id }) => id === plan)
  return login ? { kind: 'plan', login: login.id } : { kind: 'connect', ...(mine.length > 0 && { other: true as const }) }
}
/** Undefined: it is no start in the cloud of its own, so the server says who pays. */
export function usePay(cloud: boolean, agent: string | null | undefined, plan: string | null | undefined): Pay | undefined {
  const view = usePlansView()
  const access = useQuery({ ...ACCESS, enabled: cloud, retry: false })
  if (!cloud) return undefined
  const pay = payOf(agent, view, access.data, plan)
  return pay.kind === 'unknown' && access.isPending ? { kind: 'reading' } : pay
}
interface Seen {
  agent: string | null | undefined
  pay: Pay | undefined
}
/** Whether the person saw who pays for what is sent. One that was picked was seen where it was picked, the usual one in the tray. */
export const sawPayer = (tray: Seen, sent: Seen, plan: string | null | undefined) => plan !== undefined || (tray.agent === sent.agent && samePay(tray.pay, sent.pay))
/** A start that waits, and nothing is wrong: the tray did not show yet who pays. `seen`: what this says instead, which counts as seen. */
export class NotSeen extends Error {
  constructor(words: string, readonly seen?: Seen) {
    super(words)
  }
}
const samePay = (a: Pay | undefined, b: Pay | undefined) => a?.kind === b?.kind && (a?.kind !== 'plan' || a.login === (b as typeof a).login)
export const ACCESS = { queryKey: ['agents-access'], queryFn: () => call('agents.access') }
/** A machine of its own: one that is on already has the payer of its first session. */
export const ownMachine = (start: Start | undefined) => start?.start.where.value.kind === 'cloud' && !start.start.where.value.machine
export type Start = Awaited<ReturnType<typeof askUsual>>

/** What a session would start with, and what else the person can choose. `here`: the project is in the list. One that only the last run had is asked about once it is. */
export function useStart(project: { id: string; server: CoreServerName } | undefined, chosen: Intent, here = true) {
  // A service that came up since a refusal is asked again, without a press.
  const up = useLocalReady()
  const wish = wishOf(chosen)
  const usual = Object.keys(wish).length === 0
  const asked = useQuery({
    // An empty choice says "the default", and a missing one leaves it to what is usual.
    queryKey: ['start', project?.server, project?.id, wish, Object.keys(wish).sort().join(), project?.server === 'local' && up],
    enabled: !!project && here,
    // Until the answer is there: what stands on the page, or else what stood on it when the person was last here. It is
    // marked as such (`isPlaceholderData`), so a send never takes it for the answer.
    placeholderData: (before: Start | undefined) => before ?? (project && lastStart(project)),
    queryFn: () => askUsual(project!.server, { project: project!.id, text: '', ...wish }),
  })
  const known = usual && !asked.isPlaceholderData ? asked.data : undefined
  const [id, server] = [project?.id, project?.server]
  useEffect(() => {
    if (id === undefined || !server || !known) return
    keepUsual({ id, server }, known)
  }, [id, server, known])
  return asked
}

/** The projects that had no repository when New session last asked. It does not open with one of them. */
const useBare = scopedStore<Record<string, true>>(() => ({}))
const setBare = (id: string, yes: boolean) => useBare.setState(({ [id]: _, ...rest }) => (yes ? { ...rest, [id]: true } : rest), true)
export const hasRepository = (id: string) => setBare(id, false)
/** Those that this page skips. It only grows while the page is open, so nobody's words change their project on their own. */
export function useSkipped(): [readonly string[], (id: string) => void] {
  const [skipped, set] = useState(() => Object.keys(useBare.getState()))
  // One that got its repository meanwhile counts again from the next time.
  useEffect(() => {
    for (const id of Object.keys(useBare.getState())) void askUsual('cloud', { project: id, text: '' }).then(() => hasRepository(id), () => {})
  }, [])
  return [skipped, (id) => (setBare(id, true), set((all) => (all.includes(id) ? all : [...all, id])))]
}
/** Whether a start was refused because its project has no repository. */
export const isBare = (error: Error | null) => !!error && noRepository(error)

/** The plan that a start waits for, asked for under the box of New session. */
export const usePlanQuestion = scopedStore<{ now?: { agent: string; off?: boolean; plan?: string } }>(() => ({}))

/** The last answer for each project, and for each server. Without it the row under the message box is empty at first, each time New session opens. */
const useLast = scopedStore<Record<string, Start>>(() => ({}))
export const lastStart = ({ id, server }: { id: string; server: CoreServerName }): Start | undefined => useLast.getState()[id] ?? useLast.getState()[server] ?? (savedStarts.getState()[server]?.start as Start | undefined)

export function keepUsual({ id, server }: { id: string; server: CoreServerName }, known: Start) {
  useLast.setState({ [id]: known, [server]: known })
  const next = { project: id, start: shortened(known) }
  if (JSON.stringify(next) !== JSON.stringify(savedStarts.getState()[server])) savedStarts.put(server, next)
}

/** A repository can have thousands of branches, and the row shows one. */
const shortened = (start: Start): Start => (start.choices.base.length > BRANCHES ? { ...start, choices: { ...start.choices, base: start.choices.base.slice(0, BRANCHES), moreBases: true } } : start)
const BRANCHES = 20
