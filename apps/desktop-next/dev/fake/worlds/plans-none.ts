import { agents } from '../accounts'
import type { World } from '../world'
import plans from './plans'

/** The first day, with no plan connected on this computer yet. */
export default { ...plans, local: { ...plans.local, agents: agents([], []) } } satisfies World
