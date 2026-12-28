import type { World } from '../world'
import base from './default'

// A plan with a change that waits for the period's end.

export default { ...base, rest: { billing: { plan: { plan: 'teams_pro_v4', status: 'active', interval: 'month', seats: 3, cancelAtPeriodEnd: false, pendingChange: { plan: 'teams_max_v4', interval: 'month', seats: 3, at: '2027-01-01T00:00:00Z' } } } } } satisfies World
