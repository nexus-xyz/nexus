import type { World } from '../world'
import quiet from './quiet'

/** The app just opened: the session lists are still on their way. */
export default { ...quiet, listDelay: 60_000 } satisfies World
