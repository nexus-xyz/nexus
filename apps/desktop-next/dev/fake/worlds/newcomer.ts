import type { World } from '../world'
import day from './first-day'

/** The same person, before they signed in to Nexus. The engine here clones. */
export default { ...day, signedIn: false, repositories: {} } satisfies World
