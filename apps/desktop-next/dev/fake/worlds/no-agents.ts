import type { World } from '../world'
import empty from './empty'

/** The first day, and no coding agent is on this computer yet. */
export default { ...empty, rest: { agentsHere: [] } } satisfies World
