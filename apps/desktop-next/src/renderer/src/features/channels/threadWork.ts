import type { ThreadChoice, ThreadSession, ThreadTarget, TurnAnswer } from '@shared/threadPlans'
import { cloudOf, plansNow } from '@/models/cloudPlans'
import { ask } from '@/models/change'
import { keepInThread } from '@/models/sessions/lists'
import { samePerson } from '@/models/scope'
import { call } from '@/services/platform'

export interface Intent {
  agent: ThreadTarget['agent']
  choice?: ThreadChoice
}

export async function checkPlan(root: string, id: string, agent: Intent['agent']) {
  const current = samePerson()
  const plan = await call('board.verifyPlan', { root, id, agent })
  if (!current() || !plan) return null
  keepInThread(id)
  return plan
}

/** No list has this session, so what gives the plan to the others (features/plans/watch.ts) does not see it. The thread
 *  can be closed by the time its machine is up. */
async function giveClaude(root: string, id: string) {
  const plan = await checkPlan(root, id, 'claude')
  if (plan && !plan.ended) await call('plans.give', { session: id, woke: true })
}

/** Configure only the verified existing machine. The server configures a new start. */
export async function request(root: string, message: string, intent: Intent): Promise<TurnAnswer> {
  const current = samePerson()
  const { agent, choice } = intent
  const no = (refused: string, retry = true) => ({ refused, retry })
  const changed = () => no('The account or provider changed. Check your settings.', false)
  const target = await call('board.sessions')
  if (!current() || target?.agent !== agent) return changed()
  if (choice && !target.modelControls) return no('Model selection is unavailable. Check your settings.', false)
  if (agent === 'claude') {
    const approvals = cloudOf(await plansNow()).logins.filter((one) => one.agent === 'claude' && one.kept === 'computer')
    if (!current()) return changed()
    if (approvals.length !== 1) return no('Connect your default Claude plan in Settings before asking Nexus.')
  }
  let existing: ThreadSession | null = null
  if (message !== root) {
    existing = await call('board.session', { root })
    if (!current()) return changed()
    if (existing && (!existing.id || existing.root !== root)) return no('Only the person who first asked Nexus can follow up.', false)
  }
  if (choice && existing?.id && (existing.choice?.model !== choice.model || existing.choice?.effort !== choice.effort)) {
    if (existing.pending) return no('Wait for the previous answer before changing models.')
    const session = existing.id
    const plan = await checkPlan(root, session, agent)
    if (!current() || !plan || plan.ended) return no("Couldn't verify this thread. The model didn't change.")
    try {
      const { row } = await ask('cloud', 'configureSession', { session, expectedAgent: agent, model: choice.model ?? '', effort: choice.effort ?? '' })
      if (!current() || row.id !== session || row.agent !== agent || row.where.kind !== 'cloud') return changed()
      if ((choice.model && row.model !== choice.model) || (choice.effort && row.effort !== choice.effort)) return no("Nexus didn't confirm those settings.")
    } catch {
      return no("Couldn't apply the settings. The request hasn't started.")
    }
  }
  if (!current()) return changed()
  const answer = await call('board.askNexus', { root, message, agent, choice, configured: !!existing })
  // The open thread shows it when this fails, and tries again.
  if (agent === 'claude' && 'session' in answer && answer.session.id && current()) void giveClaude(root, answer.session.id).catch(() => {})
  return answer
}
