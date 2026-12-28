import type { World } from '../world'
import needs from './cloud-needs'

/** The same person takes their time in the browser. */
export default { ...needs, approves: 90_000 } satisfies World
