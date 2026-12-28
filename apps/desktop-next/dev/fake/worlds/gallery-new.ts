import { gallery, signedIn } from '../gallery'
import type { World } from '../world'

// Somebody new, in an organization that has artifacts.
export default { ...signedIn, ...gallery(0, 0, 12) } satisfies World
