import type { World } from '../world'
import plans from './cloud-plans'

/** No project has a repository, and the person's own accounts run cloud sessions. */
export default { ...plans, downloadRepos: [] } satisfies World
