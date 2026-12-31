import type { World } from '../world'
import usual from './default'

export default { ...usual, rest: { board: { channels: [], rooms: [], posts: [] } } } satisfies World
