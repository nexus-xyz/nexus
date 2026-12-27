import type { World } from '../world'
import plans from './cloud-plans'

/** As cloud-plans, and the organization runs sessions on its own machines: no plan can be used there. */
export default { ...plans, rest: { ...plans.rest, planLogins: { ...plans.rest.planLogins, claude: 'own_cloud', chatgpt: 'own_cloud' } } } satisfies World
