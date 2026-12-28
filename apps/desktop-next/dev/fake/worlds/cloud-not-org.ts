import type { World } from '../world'
import day from './default'

/** Nexus's cloud takes one organization, and the person is in another one. */
export default { ...day, coreOrgs: { of: ['org_beta'] } } satisfies World
