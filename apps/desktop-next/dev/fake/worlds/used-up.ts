import type { World } from '../world'
import base from './default'

// A member who has nothing left this month.

export default { ...base, rest: { org: { id: 'org_beta' }, pay: { remainingUsd: 0 } } } satisfies World
