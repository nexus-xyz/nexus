import type { World } from '../world'
import day from './default'

// The day, on a plan without the large machines.

export default { ...day, rest: { largeLocked: true } } satisfies World
