import type { Bot } from '@shared/rest/bots'
import { agentOf, BOT_AGENTS } from './bots'

// Who pays for a bot's runs, and why it cannot be the other. A port of crates/nexus-desktop-pages/src/bots/who_pays.rs.

export type Payer = 'plan' | 'budget'
export interface PaysFor {
  payer: Payer
  /** "Claude plan" */
  plan: string
  /** "Acme budget" */
  budget: string
  /** Why a plan cannot pay. */
  locked?: string
}

const PLANS: Record<string, string> = { claude: 'Claude plan', codex: 'ChatGPT plan' }

/** Undefined: the bot runs on a computer of the company, and this says nothing about that. `plansAllowed` undefined: not read yet. */
export function paysFor(bot: Pick<Bot, 'runsOn' | 'owner' | 'agent' | 'pays'>, org: string, plansAllowed: boolean | undefined): PaysFor | undefined {
  if (bot.runsOn !== 'cloud') return undefined
  const agent = agentOf(bot.agent)
  const plan = PLANS[agent] ?? 'Plan'
  const locked =
    bot.owner !== 'person'
      ? `Company bots are billed to ${org ? `${org}'s` : "your organization's"} budget.`
      : agent !== 'claude'
        ? BOT_AGENTS.some((one) => one.agent === agent)
          ? `A bot can't run on a ${plan} yet.`
          : 'Only Claude Code bots can run on a plan.'
        : plansAllowed === false
          ? `${org || 'Your organization'} doesn't allow personal plans.`
          : undefined
  return { payer: !locked && bot.pays === 'plan' ? 'plan' : 'budget', plan, budget: org ? `${org} budget` : 'Team budget', locked }
}

/** Who pays for a new bot that the person picked nobody for: their plan, where this app can start runs on it (`starts`). Else
 *  nobody yet: the budget pays only when a person says so. What is not known yet is no yes. */
export const firstPays = ({ starts, plansAllowed }: { starts: boolean; plansAllowed: boolean | undefined }): 'plan' | undefined => (starts && plansAllowed ? 'plan' : undefined)

export const PLAN_WAITS = 'Runs start while Nexus is open on your computer.'
export interface PlanRow {
  detail: string
  /** It cannot be picked now. */
  off: boolean
}
/** The plan among the payers. Undefined: it is not offered. `starts`: this app can start runs on it. `desktop`: it could, once the plan is connected. */
export function planRow(pays: PaysFor, { starts, desktop, taken }: { starts: boolean; desktop: boolean; /** The server has a word for plans in the cloud, and none for bots. */ taken: boolean }): PlanRow | undefined {
  if (pays.locked) return { detail: pays.locked, off: true }
  if (starts) return { detail: PLAN_WAITS, off: false }
  const chosen = pays.payer === 'plan'
  if (!desktop) return chosen ? { detail: PLAN_WAITS, off: true } : undefined
  return { detail: taken ? "Bots can't run on a plan right now." : `Connect your ${pays.plan} in Settings first.`, off: true }
}
/** What a new bot still needs before it can be created, when nobody pays for it yet. */
export const nobodyPays = (pays: PaysFor, can: Parameters<typeof planRow>[1]): string => `Nobody pays for this bot yet. ${planRow(pays, can)?.detail ?? `Your ${pays.plan} can pay for it in the desktop app.`}`
