import { agents } from '../accounts'
import type { World } from '../world'
import empty from './empty'

/** The first day without an account: agents are here, and no plan is connected. */
export default { ...empty, cloud: {}, local: { agents: agents([], []) } } satisfies World
