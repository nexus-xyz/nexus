import type { World } from '../world'
import base from './default'

// A plan that was cancelled and still runs until the period ends.

export default { ...base, rest: { billing: { plan: { plan: 'teams_pro_v4', status: 'active', interval: 'month', seats: 3, cancelAtPeriodEnd: true, currentPeriodEnd: '2027-01-01T00:00:00Z', pendingChange: null } } } } satisfies World
