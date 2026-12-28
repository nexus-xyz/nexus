import type { World } from '../world'
import day from './default'

/** As cloud-not-org for the first two looks (the picture loads the page twice), and then the cloud takes everybody. */
export default { ...day, coreOrgs: { of: [], opensAfter: 2 } } satisfies World
