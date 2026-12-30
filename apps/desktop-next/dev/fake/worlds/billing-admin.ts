import type { World } from '../world'
import base from './default'

// An admin who may give seats out, and not change billing.

export default { ...base, rest: { admin: { bills: false } } } satisfies World
