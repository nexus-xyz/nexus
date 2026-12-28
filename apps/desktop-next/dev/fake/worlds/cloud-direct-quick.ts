import type { World } from '../world'
import direct from './cloud-direct'

/** The person types the code at once. */
export default { ...direct, approves: 3_000 } satisfies World
