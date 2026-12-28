import type { World } from '../world'
import day from './default'

/** The cloud is live, and its Gateway keeps the history of a session that is deleted. */
export default { ...day, keepsHistory: true } satisfies World
