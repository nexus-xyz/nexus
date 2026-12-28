import type { World } from '../world'
import base from './default'

// Two teams with a budget: one on its way past it, and one that used it up.

const now = new Date()
/** A week starts over on Monday (UTC). */
const monday = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate() + (7 - ((now.getUTCDay() + 6) % 7)))).toISOString()
/** A month with a third of it left, on every day that this runs: what is under the limit is on its way past it. */
const soon = new Date(now.getTime() + 10 * 86_400_000).toISOString()

export default {
  ...base,
  rest: {
    teamBudgets: {
      platform: { limitUsd: 400, spentUsd: 360, reservedUsd: 3.2, period: 'month', resetsAt: soon },
      core: { limitUsd: 50, spentUsd: 50, reservedUsd: 0, period: 'week', resetsAt: monday },
    },
  },
} satisfies World
