import type { PlansApi } from '@shared/contract'
import type { Handlers } from './types'

const text = (value: unknown, most: number): string | undefined => (typeof value === 'string' && value.length <= most ? value.trim() || undefined : undefined)

export const planHandlers: Handlers<keyof PlansApi> = {
  'plans.state': (_params, { plans }) => plans.look(),
  'plans.readAgain': (_params, { plans }) => plans.readAgain(),
  'plans.approve': ({ agent, account, email, plan, renews, after }, { plans }) => plans.approve({ agent: text(agent, 40) ?? '', account: text(account, 200) ?? '', email: text(email, 320), plan: text(plan, 100), renews: renews === true, after: text(after, 200) }),
  'plans.cancel': ({ agent }, { plans }) => plans.cancel(String(agent)),
  'plans.takeCopied': (_params, { plans }) => plans.takeCopied(),
  'plans.runs': ({ session, approval }, { plans }) => plans.runs(String(session), String(approval)),
  'plans.give': ({ session, woke }, { plans }) => plans.give(String(session), woke === true),
  'plans.startBots': ({ chosen }, { plans }) => plans.bots.start(chosen === true),
  'plans.forget': ({ id }, { plans }) => plans.forget(String(id)),
}
