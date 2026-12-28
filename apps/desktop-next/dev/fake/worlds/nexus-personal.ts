import type { World } from '../world'
import nexus from './nexus'

// Nexus for somebody with an account of their own and no organization.

export default { ...nexus, rest: { ...nexus.rest, org: { id: 'org_sam' } } } satisfies World
