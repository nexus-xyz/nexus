import type { World } from '../world'
import day from './default'

/** Projects, and no session yet. */
export default { ...day, cloud: { ...day.cloud, sessions: [] }, local: { ...day.local, sessions: [] } } satisfies World
