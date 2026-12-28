import type { World } from '../world'
import crew from './crew'

// The crew in an organization where the person is a member: their budget is one number, with no bar.

export default { ...crew, rest: { org: { id: 'org_beta' } } } satisfies World
