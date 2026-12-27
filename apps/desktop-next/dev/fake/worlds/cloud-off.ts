import type { World } from '../world'
import plans from './cloud-plans'

/** As cloud-plans, but the server lets no plan run cloud sessions now. The logins are still there. */
export default { ...plans, rest: { ...plans.rest, planLogins: { ...plans.rest.planLogins, claude: 'off', chatgpt: 'off' } } } satisfies World
