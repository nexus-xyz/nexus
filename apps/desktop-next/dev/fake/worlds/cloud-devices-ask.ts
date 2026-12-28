import type { World } from '../world'
import base from './cloud-devices'

/** As cloud-devices, and this device has no yes from its person now. */
export default { ...base, rest: { ...base.rest, planLogins: { ...base.rest.planLogins, confirm: true } } } satisfies World
