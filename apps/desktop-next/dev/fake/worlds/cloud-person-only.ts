import type { World } from '../world'
import direct from './cloud-direct'

/** A cloud session on a stored plan, read with a sign-in that is not its person's own, such as an API key. */
export default { ...direct, personOnly: ['cs_docs'] } satisfies World
