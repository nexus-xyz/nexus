import type { World } from '../world'
import base from './default'

// A plan under contract: nobody cancels it here.

export default { ...base, rest: { billing: { planCancelable: false, plan: { plan: 'teams_pro_v4', status: 'active', interval: 'month', seats: 3, currentPeriodEnd: '2027-01-01T00:00:00Z', cancelAtPeriodEnd: false, pendingChange: null } } } } satisfies World
