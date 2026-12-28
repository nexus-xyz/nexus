import type { World } from '../world'
import day from './first-day'

/** Nothing in the catalog is offered here, and the person has no accounts. */
export default { ...day, rest: { ...day.rest, connections: [], connectors: [] } } satisfies World
