import type { World } from '../world'
import base from './cloud-plans'

/** As cloud-plans. The first start was under way when the person stopped all their sessions on a plan. */
export default { ...base, rest: { ...base.rest, planLogins: { ...base.rest.planLogins, late: true } } } satisfies World
