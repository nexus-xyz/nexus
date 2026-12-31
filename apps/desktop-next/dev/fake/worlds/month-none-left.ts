import type { World } from '../world'
import base from './default'

// Every free month of the year is given.

export default { ...base, rest: { gives: { month: { open: false, plan: 'v4_plus', planName: 'Plus', monthlyUsd: 20, startedThisYear: 12, yearlyLimit: 12 } } } } satisfies World
