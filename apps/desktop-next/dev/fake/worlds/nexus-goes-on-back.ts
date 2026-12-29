import type { World } from '../world'
import day from './nexus-goes-on'
import after from './plan-then-key-back'

// The same day after the reset: the plan has room again.

export default { ...day, local: { ...day.local, agents: after.local.agents } } satisfies World
