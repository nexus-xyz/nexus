import { useEffect, useMemo } from 'react'
import type { PlanApproval, PlansView } from '@shared/contract'
import { readJson, writeJson } from '@/services/persist'
import { call, on, platform } from '@/services/platform'
import { failed } from './notices'
import { deviceStore, onScopeReset, samePerson, scopedStore } from './scope'

// What a start in the cloud needs of the person's plans. It is in the page from its first moment, so it is small:
// connecting them is ./plans.ts.

/** What the host keeps. Undefined: not read yet. */
export const useKept = scopedStore<{ view?: PlansView }>(() => ({}))

let listens = false
/** `again`: the server is asked now, not only when its last answer is old. */
export function lookAtPlans(again = false) {
  if (!listens) on('plans.state', (view) => useKept.setState({ view }))
  listens = true
  const same = samePerson()
  // With no answer at all nobody can say who pays: the page must not wait for it.
  void call(again ? 'plans.readAgain' : 'plans.state').then((view) => same() && useKept.setState({ view }), () => same() && useKept.setState(({ view }) => ({ view: view ?? { approvals: [], approving: [], offers: {}, unread: true } })))
}
// Somebody else is here: what is on the screen asks again.
onScopeReset(() => void (listens && queueMicrotask(() => lookAtPlans())))

const CLOUD_TOO = 'plans.cloudToo'
/** The agents whose plan was here before the person had an account: the cloud is offered for them once, where they look. */
export const useCloudToo = deviceStore(() => ({ agents: readJson<string[]>(CLOUD_TOO, [], (value): value is string[] => Array.isArray(value)) }))
const keepCloudToo = (agents: string[]) => (writeJson(CLOUD_TOO, agents), useCloudToo.setState({ agents }))
export function offerCloud(found: readonly string[]) {
  const { agents } = useCloudToo.getState()
  const more = found.filter((agent) => !agents.includes(agent))
  if (more.length) keepCloudToo([...agents, ...more])
}
/** It was connected, or they do not want it now. */
export const offeredCloud = (agent: string) => keepCloudToo(useCloudToo.getState().agents.filter((one) => one !== agent))

/** The logins that cloud sessions can run on now, in the person's order, and the agents whose plan the server takes. */
export interface CloudPlans {
  logins: readonly PlanApproval[]
  offered: readonly string[]
}
export function cloudOf(view: PlansView | undefined): CloudPlans {
  if (!view || view.reading || view.signInAgain) return { offered: [], logins: [] }
  // Claude's login stays with this app, which gives it to each machine. ChatGPT's is with the server.
  const works = ({ agent, kept }: Pick<PlanApproval, 'agent' | 'kept'>) => view.offers[agent] === 'on' && (kept === 'server' || (agent === 'claude' && kept === 'computer'))
  // A server from before plan logins: only this computer knows of the plan. A browser cannot. One that says `off` lets no plan run there.
  const direct = platform().has.localEngine ? ['claude', 'codex'].filter((agent) => !view.offers[agent]) : []
  const offered = [...Object.keys(view.offers).filter((agent) => view.offers[agent] === 'on'), ...direct]
  // This device may use none of them yet: a start waits for the person's yes, as for a plan that is not connected.
  if (view.confirm) return { offered, logins: [] }
  return { offered, logins: view.approvals.filter((one) => !one.idle && (works(one) || (one.kept !== 'server' && direct.includes(one.agent)))) }
}
/** Plans were connected for the cloud, or could be, and the organization's own machines take none. */
export const useOwnCloud = () => useKept(({ view }) => !!view && Object.values(view.offers).includes('own_cloud'))
/** Nexus says nothing of the plans until the person signs in once more. */
export const useSignInAgain = () => useKept((s) => !!s.view?.signInAgain)
export function usePlansView() {
  useEffect(lookAtPlans, [])
  return useKept((s) => s.view)
}
export function useCloudPlans(): CloudPlans {
  const view = usePlansView()
  return useMemo(() => cloudOf(view), [view])
}
/** The same for a start, once the server said it, or as it is after a long wait. */
export async function plansNow(): Promise<PlansView | undefined> {
  lookAtPlans()
  const known = ({ view }: { view?: PlansView }) => !!view && !view.reading
  if (!known(useKept.getState()))
    await new Promise<void>((resolve) => {
      const done = () => (clearTimeout(timer), stop(), resolve())
      const timer = setTimeout(() => done(), 20_000)
      const stop = useKept.subscribe((state) => known(state) && done())
    })
  return useKept.getState().view
}

/** Asks the server now, for a start that must run on the login it had. */
export async function readPlansNow() {
  const same = samePerson()
  const view = await call('plans.readAgain')
  if (same()) useKept.setState({ view })
}

/** The new cloud session runs on this login. The server's own reached it with the start; another goes from this computer. */
export function runsOn(session: string, login: string) {
  if (keptByServer(login)) return
  void call('plans.runs', { session, approval: login }).catch(failed("Your plan didn't reach the cloud machine"))
}
const keptByServer = (login: string) => login.startsWith('pln_')
/** What a start tells the server of the login it runs on. Undefined: a server from before plan logins hears of none. */
export const loginAt = (agent: string, login: string) => (keptByServer(login) ? login : agent === 'claude' && useKept.getState().view?.offers.claude === 'on' ? 'device' : undefined)
