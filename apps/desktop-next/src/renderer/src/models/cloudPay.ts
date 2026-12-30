import type { PlansView } from '@shared/contract'
import type { AgentAccess } from '@shared/rest/agents'
import { hasKey } from '@/lib/payers'
import { cloudOf } from './cloudPlans'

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
  if (!agent) return nexus
  // Without a key only a plan can pay, whatever is usual.
  const planOnly = taken && hasKey(access, agent) === false
  if (plan === null && !planOnly) return nexus
  const usual = planOnly || access?.agents.find((one) => one.agent === agent)?.route === 'subscription'
  if (access && !plan && !usual) return nexus
  const had = !!view?.approvals.some((one) => one.agent === agent)
  if (!view || view.reading) return { kind: 'reading' }
  if (view.unread || view.signInAgain || (!access && (had || offered.length > 0))) return { kind: 'unknown' }
  // Nobody who never connected a plan is asked about one that cannot be used.
  if (!taken) return plan || (usual && had) ? { kind: 'off' } : nexus
  const mine = logins.filter((one) => one.agent === agent)
  // One that was picked and is gone is not another one.
  const login = plan == null ? mine[0] : mine.find(({ id }) => id === plan)
  return login ? { kind: 'plan', login: login.id } : { kind: 'connect', ...(mine.length > 0 && { other: true as const }) }
}
