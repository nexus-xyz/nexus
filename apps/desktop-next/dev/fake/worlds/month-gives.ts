import type { World } from '../world'
import base from './default'

// Each friend who joins with the link gets a free month.

export default { ...base, rest: { gives: { month: { open: true, plan: 'v4_plus', planName: 'Plus', monthlyUsd: 20, startedThisYear: 2, yearlyLimit: 12 } } } } satisfies World
