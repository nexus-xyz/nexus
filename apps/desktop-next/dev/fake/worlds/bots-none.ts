import type { World } from '../world'
import bots from './bots'

// Bots are on, and the person has none.

export default { ...bots, rest: { ...bots.rest, bots: {} } } satisfies World
