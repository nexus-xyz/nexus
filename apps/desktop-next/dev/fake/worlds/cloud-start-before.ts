import type { World } from '../world'
import base from './cloud-plans'

/** As cloud-plans. The first start is one that the server had before, and it made a session. */
export default { ...base, rest: { ...base.rest, planLogins: { ...base.rest.planLogins, before: 'cs_docs' } } } satisfies World
