import type { World } from '../world'
import usual from './default'

// The same day with an engine from before `messageDelivery`: a message goes to the queue, and from there into the turn.
export default { ...usual, lacks: ['messageDelivery'] } satisfies World
