import type { World } from '../world'
import reads from './cloud-reads'

/** The same, and Gateway deletes a cloud session with all that it stores of it. */
export default { ...reads, keepsHistory: false } satisfies World
