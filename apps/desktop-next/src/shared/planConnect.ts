import type { Gateway } from './gateway'
import { PLAN_LOGINS as PATH } from './planLogins'
import { obj, seg, str } from './rest/read'

// A ChatGPT sign-in at Nexus's servers, for the host of the desktop app and for the website's page. The app never has that
// login. Claude's never goes to the server: planMachine.ts.

/** A ChatGPT sign-in at the server. */
export interface Attempt {
  id: string
  state: 'waiting' | 'connected' | 'expired' | 'cancelled' | 'failed'
  link: string
  code: string
  endsAt?: string
  why?: string
}

const STATES = ['waiting', 'connected', 'expired', 'cancelled', 'failed'] as const
/** Why it failed: the server says a code. */
const WHY: Record<string, string> = {
  plan_login_not_approved: "The sign-in wasn't approved on ChatGPT's page.",
  plan_login_duplicate: 'That ChatGPT account is already connected.',
  plan_login_taken: 'You approved with another ChatGPT account. Use the one you are connecting again.',
  plan_login_limit: 'You reached the limit of connected ChatGPT accounts. Disconnect one first.',
  plan_logins_off: "ChatGPT plans aren't available in the cloud here.",
  agent_subscriptions_off: "Your organization doesn't allow personal plans.",
}
/** Only a page of ChatGPT's own is offered. */
function attemptOf(value: unknown): Attempt {
  const one = obj(value)
  const link = str(one.url)
  const ours = URL.canParse(link) && new URL(link).protocol === 'https:' && /(^|\.)(openai|chatgpt)\.com$/.test(new URL(link).hostname)
  return { id: str(one.id), state: STATES.find((state) => state === one.state) ?? 'failed', link: ours ? link : '', code: str(one.code), endsAt: str(one.expiresAt) || undefined, why: WHY[str(one.error)] }
}
/** `login`: the one that this connects again. */
export const startChatgpt = async (gateway: Gateway, login?: string) => attemptOf(await gateway.post(`${PATH}/chatgpt`, login ? { loginId: login } : {}))
export const readAttempt = async (gateway: Gateway, id: string) => attemptOf(await gateway.get(`${PATH}/attempts/${seg(id)}`))
export const endAttempt = (gateway: Gateway, id: string) => gateway.delete<unknown>(`${PATH}/attempts/${seg(id)}`)
