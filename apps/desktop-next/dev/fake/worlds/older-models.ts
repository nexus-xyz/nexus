import type { World } from '../world'
import base from './default'

// A catalog that still offers the models before the newest.

export default { ...base, rest: { olderModels: true } } satisfies World
