import type { World } from '../world'
import free from './free-period'

// A member while the organization has a free period.

export default { ...free, rest: { ...free.rest, org: { id: 'org_beta' } } } satisfies World
