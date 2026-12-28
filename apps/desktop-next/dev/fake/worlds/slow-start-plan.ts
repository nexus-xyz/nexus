import type { World } from '../world'
import plans from './cloud-plans'

/** A cloud where a new session's machine takes its time, and the person's own Claude plan pays. */
export default { ...plans, pushesMachines: true, startStep: 1_500 } satisfies World
