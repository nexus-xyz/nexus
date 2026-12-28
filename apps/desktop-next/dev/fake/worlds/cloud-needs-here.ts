import type { World } from '../world'
import needs from './cloud-needs'

/** The same, and a folder of this computer holds the project's repository. */
export default { ...needs, repositories: { pr_app: ['github.com/acme/docs'] } } satisfies World
