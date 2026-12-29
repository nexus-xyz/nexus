import type { World } from '../world'
import day from './first-day'

/** The first day, with a server that takes one connector for each approval. */
export default { ...day, rest: { ...day.rest, oneApproval: false } } satisfies World
