import type { World } from '../world'
import day from './nexus-goes-on'

// The same, for a person whose budget is used up.

export default { ...day, rest: { ...day.rest, budget: { ...day.rest.budget, person: 100 } } } satisfies World
