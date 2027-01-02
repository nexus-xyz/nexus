import type { Bot, PauseReason, Run, RunStatus } from '@shared/rest/bots'

// Which bots show, how each one is, and what a person may do with it. A port of bots_rows.rs and bots_menu.rs.

/** The rows before "All bots" takes the rest. */
export const SIDEBAR_ROWS = 6
export const NAME_MAX = 40
/** The longest that a start usually takes. */
export const SLOW_START_MS = 2 * 60_000

const byKey = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0)
/** The person's own bots, then the company's, each by name. Their Nexus is not one of them: it has a row and a page of its own. */
export const listed = (bots: readonly Bot[]): Bot[] =>
  bots
    .filter(({ nexus }) => !nexus)
    .sort((a, b) => Number(a.owner === 'company') - Number(b.owner === 'company') || byKey(a.name.toLowerCase(), b.name.toLowerCase()) || byKey(a.id, b.id))

/** The rows of the sidebar's group. Nexus is the first and counts in no number. `more`: what "All bots" opens. `fresh`: "New
 * bot" stands there because the person has none. `rows`: how many there are in all. Undefined `bots`: they are not read, or off. */
export function groupOf(bots: readonly Bot[] | undefined, all: boolean, nexus: boolean) {
  const found = listed(bots ?? [])
  const shown = all ? found : found.slice(0, SIDEBAR_ROWS)
  const more = Math.max(0, found.length - SIDEBAR_ROWS)
  const fresh = !!bots && found.length === 0
  return { shown, more, fresh, rows: Number(nexus) + shown.length + Number(fresh) + Number(more > 0) }
}

export type BotStatus = 'idle' | 'running' | 'you' | 'failed' | 'paused'

export const overdue = (run: Run, now: number) => run.status === 'queued' && run.queuedAt !== undefined && now - run.queuedAt >= SLOW_START_MS

/** A pause wins over any run. A queued run that nothing starts for a while is not work under way. `runs`: the newest first. */
export function statusOf(bot: Bot, runs: readonly Run[] | undefined, now: number): BotStatus {
  if (bot.paused) return 'paused'
  if (runs?.some(({ status }) => status === 'running')) return 'running'
  const newest = runs?.[0]
  if (!newest || overdue(newest, now)) return 'idle'
  if (newest.status === 'queued') return 'running'
  return newest.status === 'needs_decision' ? 'you' : newest.status === 'failed' ? 'failed' : 'idle'
}
export const STATUS_WORDS: Record<BotStatus, string> = { idle: '', running: 'working', you: 'needs input', failed: 'failed', paused: 'paused' }

/** The state that a folded group shows: the one that asks the most. */
export const loudest = (all: readonly BotStatus[]): BotStatus => (['you', 'failed', 'running'] as const).find((status) => all.includes(status)) ?? 'idle'

/** Their own bot, or a company's when they are an owner or an admin. One whose owner this app cannot read: nobody. */
export const canChange = (bot: Bot, admin: boolean) => bot.owner === 'person' || (bot.owner === 'company' && admin)

const BLOCKED: Partial<Record<PauseReason, string>> = {
  quota: 'This bot reached its hourly run limit. It resumes automatically.',
  kill_switch: 'Bots are off in this organization.',
  owner_left: 'Its owner left the organization.',
  source_removed: 'The source of its trigger was removed.',
}
/** Why Resume cannot lift this pause. Gateway refuses it too. */
export const resumeBlocked = (reason: PauseReason) => BLOCKED[reason]
/** A person paused it, so a person can resume it. */
export const pausedByHand = (bot: Bot) => bot.pausedReason === 'owner' || bot.pausedReason === 'admin'

export type MenuRow = 'open' | 'rename' | 'pause' | 'resume' | 'fresh' | 'delete'
/** The menu's rows in groups. In the page's head Pause is a button of its own, so the menu there leaves it out. `fresh`: it has a conversation that can start over. */
export function menuOf(bot: Bot, admin: boolean, inHead = false, fresh = false): MenuRow[][] {
  if (!canChange(bot, admin)) return inHead ? [] : [['open']]
  const change: MenuRow[] = [...(bot.nexus ? [] : ['rename' as const]), ...(inHead ? [] : [bot.paused ? ('resume' as const) : ('pause' as const)]), ...(fresh ? ['fresh' as const] : [])]
  return [change, bot.nexus ? [] : ['delete' as const]].filter((group) => group.length > 0)
}

/** Undefined: it is empty or the same, and nothing is sent. */
export function newName(text: string, old: string): string | undefined {
  const name = [...text.trim()].slice(0, NAME_MAX).join('').trimEnd()
  return name && name !== old ? name : undefined
}

export function deleteText(bot: Bot, newest: RunStatus | undefined, org: string): string {
  const company = bot.owner === 'company'
  const active = newest === 'running' || newest === 'queued'
  const stops =
    newest === 'running'
      ? 'Its schedules and triggers stop, and the run in progress stops now.'
      : newest === 'queued'
        ? "Its schedules and triggers stop, and the queued run won't start."
        : company
          ? 'Its schedules and triggers stop, and nobody can open its chat, runs or memory.'
          : 'Its schedules and triggers stop.'
  const reach = !company ? ' You can no longer open its chat, runs or memory.' : active ? ' Nobody can open its chat, runs or memory.' : ''
  return `${company ? `Everyone in ${org || 'your organization'} loses this bot. ` : ''}${stops}${reach} This can't be undone.`
}

/** The agents that a bot can run, as Gateway names them. */
export const BOT_AGENTS = [
  { key: 'claude-code', agent: 'claude', name: 'Claude Code' },
  { key: 'codex', agent: 'codex', name: 'Codex' },
] as const
/** `claude-code` and `claude` are one agent. */
export const agentOf = (key: string) => key.replace(/-code$/, '')

const NEWER: [string, string][] = [
  ['agent', 'coding agent'],
  ['runsOn', 'place to run'],
  ['effort', 'reasoning'],
  ['fast', 'speed'],
]
/** Who can use a new bot and who pays, as the New bot dialog says it under the owner's choice. `org`: the organization's name. */
export function ownerLine(owner: 'person' | 'company', org: string): string {
  if (owner === 'person') return 'Only you can use it until you share it.'
  return org ? `Everyone in ${org} can use it. ${org}'s budget pays.` : "Everyone in your organization can use it. Its budget pays."
}

/** Why Gateway refused to save a bot, in plain words. */
/** Gateway's code when a bot would run on a plan that can't pay for its agent. It never picks another payer by itself. */
export const PLAN_CANT_PAY = 'plan_agent_unsupported'
export function refusalLine(error: { status?: number; code?: string | null; message: string }, agent: string, model: string | undefined, company?: string): string {
  // Making the organization's bot: the role can change while the dialog is open. Bots turned off say so in their own words.
  if (company !== undefined && error.status === 403 && !error.code?.startsWith('bots_policy')) return `Only ${company ? `${company}'s` : "your organization's"} owners and admins can make its bots. Make it personal instead.`
  if (error.code === 'trust_above_cap') return "Your organization doesn't allow that much trust. Pick a lower step."
  if (error.code === 'bot_name_taken') return 'You have a bot with this name. Pick another.'
  if (error.code === 'project_not_found') return "This bot works in a project that you can't open. Someone who can has to change its projects."
  if (error.code === 'project_personal') return "A company bot can only work in the organization's projects."
  if (error.code === 'agent_model_mismatch') return `${BOT_AGENTS.find((one) => one.agent === agentOf(agent))?.name ?? agent} can't run ${model ?? 'this model'}.`
  if (error.code === PLAN_CANT_PAY) return "Your plan can't pay for this agent in the cloud. Choose who pays."
  const field = error.status === 400 && NEWER.find(([name]) => error.message.includes(`unknown field \`${name}\``))
  return field ? `Nexus can't change a bot's ${field[1]} yet.` : error.message
}
