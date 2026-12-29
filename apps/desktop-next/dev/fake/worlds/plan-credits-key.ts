import type { World } from '../world'
import credits from './plan-credits'
import day from './plan-then-key'

// The same, in an organization with a key of its own.

export default { ...day, local: credits.local } satisfies World
