import type { Bot, Run } from './rest/bots'

// How a bot is, from its newest runs. The sidebar's rows and the host's watch (src/shared/botWatch.ts) read it alike.

/** The longest that a start usually takes. */
export const SLOW_START_MS = 2 * 60_000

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
