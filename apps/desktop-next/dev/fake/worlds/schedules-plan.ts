import { agents, work } from '../accounts'
import type { World } from '../world'
import plans from './plans'
import schedules from './schedules'

/** Schedules of somebody whose Claude plan is signed in here, and who never said who pays. */
export default { ...schedules, local: { ...schedules.local, agents: agents([work], []) }, rest: plans.rest } satisfies World
