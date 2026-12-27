import type { World } from '../world'
import base from './default'

// Signed in to an organization where the person is a member: they read, and ask an admin.

export default { ...base, rest: { org: { id: 'org_beta' } } } satisfies World
