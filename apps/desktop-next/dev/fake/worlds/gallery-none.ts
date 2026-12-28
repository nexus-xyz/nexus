import { gallery, signedIn } from '../gallery'
import type { World } from '../world'

// No artifact anywhere.
export default { ...signedIn, ...gallery(0, 0, 0) } satisfies World
