import type { World } from '../world'
import plan from './cloud-plan'

/** As slow-start-plan, and no plan is connected yet: the desktop app connects its own. */
export default { ...plan, pushesMachines: true, startStep: 1_500 } satisfies World
