import { keepsLogins, readLogins } from '@shared/planLogins'
import { GatewayError, type Gateway } from '@shared/gateway'
import { obj } from '@shared/rest/read'
import type { Approving, EventName, Events, PlanApproval, PlansApi } from '@shared/contract'
import { given, has, now, view } from './plansSample'

// What a person does with a plan in `npm run dev:web`. It comes with the first of it.

type Emit = <E extends EventName>(event: E, payload: Events[E]) => void
const timers = new Map<string, ReturnType<typeof setTimeout>[]>()
let made = 0

/** As the host after an approval: Claude's stays on this computer, ChatGPT's is with the server. */
async function add(one: Omit<PlanApproval, 'id' | 'kept'>, gateway: Gateway) {
  has.approvals = has.approvals.filter(({ agent, account }) => agent !== one.agent || account !== one.account)
  if (given) return void has.approvals.push(one.agent === 'claude' ? { ...one, id: `c_${++made}`, kept: 'computer' } : { ...one, id: `pln_${++made}`, kept: 'server' })
  if (one.agent === 'claude' || !keepsLogins(has.offers[one.agent])) return void has.approvals.push({ ...one, id: `c_${++made}`, kept: one.agent === 'claude' ? 'computer' : 'nowhere' })
  await gateway.post('/v1/plan-logins/sample', { maker: 'chatgpt', email: one.email })
  const { logins } = await readLogins(gateway)
  has.approvals.push({ ...logins.at(-1)!, account: one.account })
}

const set = (agent: string, next: Omit<Approving, 'agent'> | undefined, emit: Emit) => {
  has.approving = [...has.approving.filter((one) => one.agent !== agent), ...(next ? [{ ...next, agent }] : [])]
  emit('plans.state', now())
}
export function cancel(agent: string, emit: Emit) {
  timers.get(agent)?.forEach(clearTimeout)
  set(agent, undefined, emit)
}
export function approve({ agent, account, email, plan }: PlansApi['plans.approve']['params'], gateway: Gateway, emit: Emit) {
  cancel(agent, emit)
  const id = `cloud:${++made}`
  const claude = agent === 'claude'
  set(agent, { id, account, state: 'starting' }, emit)
  if (given?.next) return void set(agent, { id, account, state: 'failed', ...given.next }, emit)
  timers.set(agent, [
    setTimeout(() => set(agent, { id, account, state: 'waiting', ...(claude ? { link: 'https://claude.com/cai/oauth/authorize?client_id=fake' } : { link: 'https://auth.openai.com/codex/device', code: 'NEXS-0420', codeEndsAt: new Date(Date.now() + 15 * 60_000).toISOString() }) }, emit), 400),
    setTimeout(() => void add({ agent, account, email, plan }, gateway).then(() => set(agent, undefined, emit)), claude ? 2_400 : 6_000),
  ])
}
/** A plan from this computer reaches the session's machine, or its agent asks for a code there. */
export function runs(session: string, approval: string, gateway: Gateway, emit: Emit) {
  const agent = has.approvals.find(({ id }) => id === approval)?.agent
  if (!agent) throw new Error("That plan is no longer connected.")
  if (has.offers[agent] === 'on') return void give(session, gateway, emit)
  const set = (state: 'waiting' | 'given' | 'code') => {
    has.machines = { ...has.machines, [session]: { state, agent, machine: `cm_${session}` } }
    emit('plans.state', now())
  }
  set('waiting')
  setTimeout(() => set(agent === 'claude' ? 'given' : 'code'), 600)
}
/** As src/shared/planMachine.ts, without the login: this page has none. */
export async function give(session: string, gateway: Gateway, emit: Emit) {
  await view(gateway)
  if (given || has.confirm || has.offers.claude !== 'on') return
  try {
    if (obj(await gateway.get(`/v1/sessions/${session}/plan-login`)).loginId !== 'device') return
    const { wanted } = obj(await gateway.get(`/v1/sessions/${session}/plan-login/machine`))
    const mine = has.approvals.some(({ agent }) => agent === 'claude')
    if (wanted === true && mine) await gateway.post(`/v1/sessions/${session}/plan-login/machine`, { sealed: 'sample' })
    has.machines = { ...has.machines, [session]: { state: wanted === true && !mine ? 'missing' : 'given', agent: 'claude', machine: `cm_${session}` } }
    emit('plans.state', now())
  } catch (error) {
    if (!(error instanceof GatewayError)) throw error
  }
}
/** As src/host/plans/bots.ts: one look. */
export const startBots = async (gateway: Gateway) => void (now().bots && (await gateway.post('/v1/bots/plan/claim', { computerId: 'sample', agents: ['claude-code'] })))
export function forget(id: string, emit: Emit) {
  has.approvals = has.approvals.filter((one) => one.id !== id)
  emit('plans.state', now())
}
