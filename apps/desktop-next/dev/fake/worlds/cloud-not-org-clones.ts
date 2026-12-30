import type { World } from '../world'
import clones from './clones'

/** As cloud-not-org, on an engine that clones. */
export default { ...clones, coreOrgs: { of: ['org_beta'] } } satisfies World
