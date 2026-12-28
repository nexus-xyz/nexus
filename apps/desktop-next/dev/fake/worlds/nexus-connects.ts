import type { World } from '../world'
import nexus from './nexus'

/** As `nexus`, and the person approves in the browser a moment after it opens. */
export default { ...nexus, approves: 500 } satisfies World
