import type { World } from '../world'
import base from './meetings'

// Not an owner or admin.

export default { ...base, rest: { ...base.rest, org: { id: 'org_beta' } } } satisfies World
