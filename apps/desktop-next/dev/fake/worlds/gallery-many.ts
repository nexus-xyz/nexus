import { gallery, signedIn } from '../gallery'
import type { World } from '../world'

// 500 artifacts.
export default { ...signedIn, ...gallery(150, 60, 290) } satisfies World
