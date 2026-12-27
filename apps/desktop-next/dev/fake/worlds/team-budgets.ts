import type { World } from '../world'
import base from './default'

// Two teams with a budget: one on its way past it, and one that used it up.

const now = new Date()
const next = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth() + 1, 1)).toISOString()
/** A week starts over on Monday (UTC). */
const monday = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate() + (7 - ((now.getUTCDay() + 6) % 7)))).toISOString()
/** What leads to `n` at the month's end at this pace. */
const heading = (n: number) => {
  const start = Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), 1)
  return Math.round(n * 100 * Math.min(1, Math.max(86_400_000, now.getTime() - start) / (Date.parse(next) - start))) / 100
}

export default {
  ...base,
  rest: {
    teamBudgets: {
      platform: { limitUsd: 400, spentUsd: heading(460), reservedUsd: 3.2, period: 'month', resetsAt: next },
      core: { limitUsd: 50, spentUsd: 50, reservedUsd: 0, period: 'week', resetsAt: monday },
    },
  },
} satisfies World
