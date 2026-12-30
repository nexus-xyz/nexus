import type { PlanApproval, PlanOffer } from './contract'
import { type Gateway, GatewayError } from './gateway'
import { list, obj, seg, str } from './rest/read'

// The plan logins that Nexus's servers keep (Gateway, `/v1/plan-logins`): each person's own, write only, off until a
// maker's switch is on. For Claude they keep none, and only say whether a cloud session can run on it.

export const PLAN_LOGINS = '/v1/plan-logins'
/** The agent that a maker's plan runs, and what the plan is called. */
const AGENTS: Record<string, string> = { claude: 'claude', chatgpt: 'codex' }
const NAMES: Record<string, string> = { claude: 'Claude', chatgpt: 'ChatGPT' }

export interface Logins {
  /** By agent. */
  offers: Record<string, PlanOffer>
  logins: PlanApproval[]
  /** The server wants a sign-in that says which app it is from. */
  signInAgain?: true
  /** Where the person allows this device, while it may not use the logins. */
  confirm?: string
}
/** One that this app does not know is none. */
const offerOf = (value: unknown): PlanOffer => (value === 'on' || value === 'organization' || value === 'own_cloud' ? value : 'off')
/** The server takes logins of this maker, whether or not a session can run on one. */
export const keepsLogins = (offer: PlanOffer | undefined) => offer === 'on' || offer === 'own_cloud'
export const OWN_CLOUD = "Your organization runs sessions on its own machines, so your Claude and ChatGPT plans can't be used there."
export const CONFIRM_DEVICE = 'plan_login_confirm_device'
/** The person stopped all their sessions on a plan. None of those gets it again, also one that had not started yet. */
export const SESSION_STOPPED = 'plan_login_session_stopped'
export const STOPPED_WORDS = 'You stopped the cloud sessions on your plans. Start a new session to continue.'

export function loginOf(value: unknown, offers: Record<string, PlanOffer>): PlanApproval | undefined {
  const one = obj(value)
  const agent = AGENTS[str(one.maker)]
  if (!agent || !str(one.id)) return undefined
  const idle = one.state !== 'ready' ? 'ended' : !keepsLogins(offers[agent]) ? 'off' : undefined
  return { id: str(one.id), agent, email: str(one.email) || str(one.label) || undefined, plan: str(one.plan) ? `${NAMES[str(one.maker)]} ${str(one.plan)[0]!.toUpperCase()}${str(one.plan).slice(1)}` : undefined, kept: 'server', ...(idle && { idle }) }
}

/** The person's logins, in their order. A server from before them says nothing of any maker, one that has them off says `off`. */
/** `maxAge`: 0 asks now, for who knows that it may have changed. `bots`: the desktop app gives the person's bots their Claude
 *  sign-in also while the server has Claude on (src/host/plans). To a desktop app that does not say so, the server is
 *  silent about Claude, because the older ones then stop the bots. */
export async function readLogins(gateway: Gateway, maxAge?: number, bots = false): Promise<Logins> {
  try {
    const answer = obj(await gateway.shared(bots ? `${PLAN_LOGINS}?bots=true` : PLAN_LOGINS, maxAge))
    const offers = Object.fromEntries(list(answer.makers).flatMap((one) => (AGENTS[str(one.maker)] ? [[AGENTS[str(one.maker)]!, offerOf(one.offer)]] : [])))
    return { offers, logins: list(answer.logins).flatMap((one) => loginOf(one, offers) ?? []), ...(str(answer.confirmUrl) && { confirm: str(answer.confirmUrl) }) }
  } catch (error) {
    // A server from before them. `plan_logins_off` was the word of one that had them all off.
    if (error instanceof GatewayError && (error.status === 404 || error.code === 'plan_logins_off')) return { offers: {}, logins: [] }
    if (error instanceof GatewayError && error.code === 'sign_in_required') return { offers: {}, logins: [], signInAgain: true }
    throw error
  }
}

export const ALLOW_FIRST = 'Allow this device in Nexus first. Then you can use your plans here.'
export const SIGN_IN_AGAIN = 'Sign in to Nexus again once to use your plans in the cloud.'
/** Any other refusal is in the server's words. */
const REFUSED: Record<string, (plan: string) => string> = {
  plan_login_not_found: (plan) => `This account is no longer connected. Connect ${plan} again.`,
  plan_login_reconnect: (plan) => `${plan} needs a new approval. Press “Connect again”.`,
  plan_logins_off: (plan) => `${plan} plans aren't available in the cloud here.`,
  agent_subscriptions_off: () => "Your organization doesn't allow personal plans.",
  sign_in_required: () => SIGN_IN_AGAIN,
  plan_login_own_cloud: () => OWN_CLOUD,
  [CONFIRM_DEVICE]: () => ALLOW_FIRST,
  [SESSION_STOPPED]: () => STOPPED_WORDS,
  plan_login_start_only: () => 'Start a new session to use this account.',
  not_configured: (plan) => `Nexus can't use ${plan} plans in the cloud right now because of a problem on its servers. Try again later.`,
  plan_login_busy: () => 'Other sign-ins are still open. Try again in a few seconds.',
}
export const refusalOf = (error: unknown, agent: string) => (error instanceof GatewayError ? REFUSED[error.code ?? '']?.(planOf(agent)) : undefined)
const planOf = (agent: string) => (agent === 'codex' ? 'ChatGPT' : 'Claude')
export const removeLogin = (gateway: Gateway, id: string) => gateway.delete<unknown>(`${PLAN_LOGINS}/${seg(id)}`)
/** What a start and a session name in place of a login of the server's: the person's own app has it. */
export const ON_DEVICE = 'device'
/**
 * The person disconnected the Claude plan that their device keeps: the server ends the agents that run on it, and their
 * machines drop it. A server from before that knows no such login.
 */
export const endOnMachines = (gateway: Gateway) =>
  removeLogin(gateway, ON_DEVICE).catch((error: unknown) => {
    if (!(error instanceof GatewayError && error.status === 404)) throw error
  })
