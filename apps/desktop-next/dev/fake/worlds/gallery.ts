import { gallery, signedIn } from '../gallery'
import type { World } from '../world'

// About 40 artifacts: some of the person's own, some given to them, some of the organization.
export default { ...signedIn, ...gallery(14, 9, 17) } satisfies World
