import type { World } from '../world'
import base from './default'

// Signed in, and Gateway fails every read: what each page says when it cannot load.

export default { ...base, rest: { down: true } } satisfies World
