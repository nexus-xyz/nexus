import type { World } from '../world'
import ask from './ask'

// The Nexus models of every maker, to see that each has its mark.

export default { ...ask, rest: { allMakers: true } } satisfies World
