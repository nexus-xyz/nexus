import type { World } from '../world'
import base from './default'

// A server that takes no payments.

export default { ...base, rest: { billing: { off: true } } } satisfies World
