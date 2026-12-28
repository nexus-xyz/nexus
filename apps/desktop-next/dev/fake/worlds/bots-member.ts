import type { World } from '../world'
import bots from './bots'

// The bots of an organization where the person is a member: the company's are only theirs to read.

export default { ...bots, rest: { ...bots.rest, org: { id: 'org_beta' } } } satisfies World
