import type { World } from '../world'
import { ago } from '../data'
import many from './nexus-many'

// The person paused Nexus an hour ago.

export default { ...many, rest: { ...many.rest, nexus: { ...many.rest.nexus, pausedAt: ago(60) } } } satisfies World
