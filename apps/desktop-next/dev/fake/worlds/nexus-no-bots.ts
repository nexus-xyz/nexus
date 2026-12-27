import type { World } from '../world'
import many from './nexus-many'

// The organization has turned bots off. Nexus's own agent is on.

export default { ...many, rest: { ...many.rest, features: { bots: false } } } satisfies World
