import type { World } from '../world'
import base from './default'

// An admin whom an owner allowed to change billing.

export default { ...base, rest: { admin: { bills: true } } } satisfies World
