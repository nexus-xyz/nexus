import { useQuery } from '@tanstack/react-query'
import type { Choice } from '@shared/nexus-kit/protocol/types'
import type { Bot, BotChange } from '@shared/rest/bots'
import { useAccess } from '@/models/access'
import { useKept, usePlansView } from '@/models/cloudPlans'
import { failed, notify } from '@/models/notices'
import { samePerson, scopedStore } from '@/models/scope'
import { useLists } from '@/models/sessions'
import { core } from '@/services/core'
import { call, platform } from '@/services/platform'
import { keep, startBots } from '../api'
import { agentOf, BOT_AGENTS, PLAN_CANT_PAY, refusalLine } from '../rules/bots'
import { chatGPTLogin, needsComputer, newPays, paysFor, type PaysFor, planRow } from '../rules/pays'

// What a bot runs on: its model and who pays.

/** Whether the popover of the bot's page that says who pays is open. A run's note opens it too. */
export const useGauge = scopedStore(() => ({ open: false }))

/** Whose budget it is, and whether a plan may pay there. */
export function usePayer() {
  const { signedIn, personal, orgName, features } = useAccess()
  const access = useQuery({ queryKey: ['agents-access'], queryFn: () => call('agents.access'), enabled: signedIn, retry: false }).data
  return { chatgpt: features.botChatgpt === true, org: personal ? '' : orgName, plansAllowed: access?.plansAllowed, access }
}
export function usePays(bot: Pick<Bot, 'runsOn' | 'owner' | 'agent' | 'pays'>) {
  const { org, plansAllowed, chatgpt } = usePayer()
  return paysFor(bot, org, plansAllowed, chatgpt)
}

export function usePlanRow(pays: PaysFor) {
  const { plansAllowed } = usePayer()
  return planRow(pays, usePlansView(), platform().has.localEngine, plansAllowed)
}
export function useNewPays(bot: Pick<Bot, 'runsOn' | 'owner' | 'agent' | 'pays'>) {
  const { org, access, chatgpt } = usePayer()
  return newPays(bot, org, usePlansView(), access, platform().has.localEngine, chatgpt)
}
/** The bot API takes a payer but no account id. Never silently substitute another account. */
export function planLocked(pays: PaysFor | undefined, allowed: boolean | undefined, account?: string): string | undefined {
  if (!pays) return "A bot can't run on a plan here."
  const view = useKept.getState().view
  const row = planRow(pays, view, platform().has.localEngine, allowed)
  if (!row || row.off) return row?.detail ?? "A bot can't run on a plan here."
  if (pays.agent === 'codex' && account && account !== chatGPTLogin(view)?.id) return 'Bots can only use the default ChatGPT cloud account.'
}

/** Shows at once, and goes back if Gateway refuses. `budget`: what the person can choose when a plan can't pay for it. */
export async function changeBot(bot: Bot, change: BotChange, budget = 'the budget'): Promise<boolean> {
  const same = samePerson()
  const { model, effort, ...rest } = change
  keep({ ...bot, ...rest, ...('model' in change && { model: model ?? undefined }), ...('effort' in change && { effort: effort ?? undefined }) })
  try {
    const now = await call('bots.change', { bot: bot.id, change })
    if (same()) keep(now)
    if (same() && bot.pays === 'plan' && change.pays === 'plan' && !change.agent && agentOf(now.agent) === 'codex') notify('ChatGPT login authorized for this bot')
    if (same() && (change.pays || change.agent) && needsComputer(now)) startBots(true)
    return true
  } catch (error) {
    if (!same()) return false
    keep(bot)
    const refusal = error as { status?: number; code?: string | null; message: string }
    if (refusal.status) notify(`${bot.name} didn't change`, { tone: 'error', description: refusalLine(refusal, change.agent ?? bot.agent, change.model ?? undefined), ...(refusal.code === PLAN_CANT_PAY && { stays: true, action: { label: `Use ${budget}`, run: () => void changeBot(bot, { ...change, pays: 'credits' }, budget) } }) })
    else failed(`Couldn't change ${bot.name}`)(error)
    return false
  }
}

/** The levels that a bot can carry. */
const EFFORTS: readonly Choice[] = [
  { value: 'low', name: 'Low' },
  { value: 'medium', name: 'Medium' },
  { value: 'high', name: 'High' },
  { value: 'xhigh', name: 'Extra high' },
  { value: 'max', name: 'Max' },
]
const MAKERS: Record<string, string> = { claude: 'anthropic', codex: 'openai' }

export interface Offered {
  agent: Choice[]
  model: Choice[]
  effort: Choice[]
  mode: Choice[]
}
/** What a bot can run on: what a new cloud session could, or without a project in the cloud, Gateway's list of models. */
export function useOffered(agentKey: string, model: string | undefined, projects: readonly string[]): { offered: Offered | undefined; project: string | undefined } {
  const agent = agentOf(agentKey)
  const project = useLists((s) => (s.projects.find(({ id, server }) => server === 'cloud' && projects.includes(id)) ?? s.projects.find(({ server }) => server === 'cloud'))?.id)
  const offered = useQuery({
    queryKey: ['bot-choices', project, agent, model],
    staleTime: 60_000,
    placeholderData: (was: Offered | undefined, query) => (query?.queryKey[2] === agent ? was : undefined),
    queryFn: async (): Promise<Offered> => {
      const agents = BOT_AGENTS.map(({ agent: value, name }) => ({ value, name }))
      if (!project) {
        const models = (await call('policy.models')).filter(({ provider, allowed, comingSoon, service }) => provider === MAKERS[agent] && allowed && !comingSoon && !service)
        return { agent: agents, model: models.map(({ id: value, name }) => ({ value, name })), effort: [...EFFORTS], mode: [] }
      }
      const { choices } = await core('cloud').call('resolveSessionStart', { project, text: '', where: { kind: 'cloud' }, agent, ...(model && { model }) })
      return { agent: agents, model: choices.model, effort: choices.effort.filter(({ value }) => EFFORTS.some((one) => one.value === value)), mode: [] }
    },
  }).data
  return { offered, project }
}
