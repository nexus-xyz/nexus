import type { World } from '../world'
import base from './default'

// An older Gateway: it counts money, and not what agents, the cloud and shared pages did.

export default { ...base, rest: { counts: false } } satisfies World
