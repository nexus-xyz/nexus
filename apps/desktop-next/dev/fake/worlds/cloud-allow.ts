import type { World } from '../world'
import base from './cloud-plans'

/** As cloud-plans, with a session on Claude, and this device has no yes from its person yet. */
export default { ...base, rest: { ...base.rest, planLogins: { ...base.rest.planLogins, sessions: { cs_docs: { loginId: 'device', canChange: false } }, confirm: true } } } satisfies World
