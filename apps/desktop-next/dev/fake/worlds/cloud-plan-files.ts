import type { World } from '../world'
import plans from './cloud-plans'

/** As cloud-plans, and the cloud takes files on a start that the person's plan pays for. */
export default { ...plans, planAttachments: true } satisfies World
