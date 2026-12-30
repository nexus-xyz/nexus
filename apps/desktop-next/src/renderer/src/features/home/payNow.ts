import { throughNexus } from '@/lib/payers'
import { SIGN_IN_AGAIN } from '@shared/planLogins'
import { plansNow, useKept } from '@/models/cloudPlans'
import { queryClient } from '@/services/query'
import { ACCESS, NotSeen, type Pay, payOf } from './startWith'

/** The same as the tray shows, read afresh at a send. Nobody pays by accident: what cannot be read is an error. */
export async function payNow(agent: string | null | undefined, plan: string | null | undefined): Promise<Exclude<Pay, { kind: 'reading' | 'unknown' }>> {
  const [view, access] = await Promise.all([plansNow(), queryClient.ensureQueryData(ACCESS).catch(() => undefined)])
  const pay = payOf(agent, view, access, plan)
  if (pay.kind !== 'reading' && pay.kind !== 'unknown') return pay
  if (view?.signInAgain) throw new Error(`${SIGN_IN_AGAIN} This session didn't start.`)
  throw new Error("Couldn't check the billing for this session, so it didn't start. Try again.")
}

/** What a start says instead of going on, when the tray did not show yet who pays. The next send starts it. */
export function notSeen(agent: string | null | undefined, pays: Pay | undefined): NotSeen {
  const email = pays?.kind === 'plan' ? useKept.getState().view?.approvals.find(({ id }) => id === pays.login)?.email : undefined
  const payer = pays?.kind === 'plan' ? `your ${agent === 'codex' ? 'ChatGPT' : 'Claude'} plan${email ? ` (${email})` : ''}` : pays?.kind === 'nexus' ? throughNexus(agent) : undefined
  return payer ? new NotSeen(`This session will use ${payer}.`, { agent, pay: pays }) : new NotSeen('The billing for this session just changed. Check it next to the model, then start.')
}
