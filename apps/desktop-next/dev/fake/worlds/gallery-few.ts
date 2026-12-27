import { gallery, signedIn } from '../gallery'
import type { World } from '../world'

// Three artifacts, all the person's own.
export default { ...signedIn, ...gallery(3, 0, 0) } satisfies World
