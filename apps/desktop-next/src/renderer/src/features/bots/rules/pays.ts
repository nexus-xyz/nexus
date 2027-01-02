import type { PlansView } from '@shared/contract'
import type { AgentAccess } from '@shared/rest/agents'
import type { Bot } from '@shared/rest/bots'
import { payOf } from '@/models/cloudPay'
import { cloudOf } from '@/models/cloudPlans'
import { agentOf, BOT_AGENTS } from './bots'

export type Payer = 'plan' | 'budget'
export interface PaysFor {
  payer: Payer
  agent: string
  plan: string
  budget: string
  locked?: string
}

export const planName = (agent: string) => agentOf(agent) === 'codex' ? 'ChatGPT plan' : agentOf(agent) === 'claude' ? 'Claude plan' : 'plan'

/** Only Claude needs an open desktop app to deliver its login. A local bot's agent runs on that computer's own sign-in. */
export const needsComputer = (bot: Pick<Bot, 'agent' | 'pays'> & Partial<Pick<Bot, 'runsOn'>>) => bot.runsOn !== 'local' && bot.pays === 'plan' && agentOf(bot.agent) === 'claude'

type Billing = Pick<Bot, 'runsOn' | 'owner' | 'agent' | 'pays'>
export function paysFor(bot: Billing, org: string, plansAllowed: boolean | undefined, chatgpt: boolean): PaysFor | undefined {
  if (bot.runsOn !== 'cloud') return undefined
  const agent = agentOf(bot.agent)
  const locked =
    bot.owner !== 'person'
      ? `Company bots are billed to ${org ? `${org}'s` : "your organization's"} budget.`
      : !BOT_AGENTS.some((one) => one.agent === agent)
        ? 'Only Claude Code and Codex bots can run on a plan.'
        : plansAllowed === false
          ? `${org || 'Your organization'} doesn't allow personal plans.`
          : undefined
  const unavailable = agent === 'codex' && !chatgpt ? 'ChatGPT billing is unavailable for bots on this server.' : undefined
  return {
    agent,
    payer: !locked && bot.pays === 'plan' ? 'plan' : 'budget',
    plan: planName(agent),
    budget: org ? `${org} budget` : 'Team budget',
    locked: locked ?? unavailable,
  }
}

export const PLAN_WAITS = 'Runs start while Nexus is open on your computer.'
export interface PlanRow {
  detail: string
  off: boolean
}

/** A bot cannot enter a device code on a new machine. Only a connected cloud login can run Codex unattended. */
export function chatGPTLogin(view: PlansView | undefined) {
  if (view?.unread) return undefined
  return cloudOf(view).logins.find((one) => one.agent === 'codex' && one.kept === 'server')
}

export function planRow(pays: PaysFor, view: PlansView | undefined, desktop: boolean, allowed: boolean | undefined): PlanRow | undefined {
  if (pays.locked) return { detail: pays.locked, off: true }
  if (pays.agent === 'codex') {
    if (!view || view.reading || allowed === undefined) return { detail: 'Checking your ChatGPT plan…', off: true }
    if (view.unread || view.signInAgain) return { detail: 'Check your Nexus sign-in and try again.', off: true }
    if (view.confirm) return { detail: 'Allow this device to use your plans first.', off: true }
    if (view.offers.codex !== 'on') return { detail: 'ChatGPT plans are unavailable for cloud runs.', off: true }
    if (!chatGPTLogin(view)) return { detail: 'Connect your ChatGPT plan for cloud sessions in Settings first.', off: true }
    return { detail: 'Uses your ChatGPT plan for cloud sessions.', off: false }
  }
  if (view?.bots) return { detail: PLAN_WAITS, off: false }
  if (!desktop) return pays.payer === 'plan' ? { detail: PLAN_WAITS, off: true } : undefined
  return { detail: view?.offers.claude ? "Bots can't run on a plan right now." : `Connect your ${pays.plan} in Settings first.`, off: true }
}

/** Respect the cloud route. An unavailable plan never silently switches a personal bot to the budget. */
export function newPays(bot: Billing, org: string, view: PlansView | undefined, access: AgentAccess | undefined, desktop: boolean, chatgpt: boolean) {
  const allowed = access?.plansAllowed
  const pays = paysFor(bot, org, allowed, chatgpt)!
  const { budget } = pays
  if (bot.pays === 'credits' || (pays.locked && bot.pays !== 'plan')) return { pays: 'credits' as const, budget }
  const row = planRow(pays, view, desktop, allowed)
  const usual = pays.agent !== 'codex' || payOf('codex', view, access, undefined).kind === 'plan'
  if (allowed && row && !row.off && (bot.pays === 'plan' || usual)) return { pays: 'plan' as const, budget }
  const why = !row ? `Your ${pays.plan} can pay for it in the desktop app.` : row.off ? row.detail : 'Choose who pays in the model picker.'
  return { pays: undefined, budget, missing: `Nobody pays for this bot yet. ${why}` }
}
