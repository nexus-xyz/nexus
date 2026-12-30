import type { FakeBots } from '../routes/bots'
import type { World } from '../world'
import bots from './bots'

// The bots, and no budget left.

export default { ...bots, rest: { bots: { ...(bots.rest!.bots as FakeBots), broke: true } } } satisfies World
