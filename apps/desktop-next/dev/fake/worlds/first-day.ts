import { agents, work } from '../accounts'
import { newcomer } from '../newcomer'
import type { World } from '../world'
import plans from './plans'

/** The first day of somebody who uses Claude Code on this computer already: nothing is connected, and GitHub has nothing
 *  picked. What the app opens in their browser they approve after a moment. */
export default { ...plans, approves: 1_200, local: { ...plans.local, agents: agents([work], []) }, rest: { ...plans.rest, ...newcomer, github: { picked: false } } } satisfies World
