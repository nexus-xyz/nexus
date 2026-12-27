import type { World } from '../world'
import base from './default'

// Signed in to the person's own space: nobody else is in it.

export default { ...base, rest: { org: { id: 'org_sam' } } } satisfies World
