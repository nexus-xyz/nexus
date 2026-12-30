import type { World } from '../world'
import inbox, { questions } from './inbox'

// Agents that ask with choices, and nothing else.
export default { ...inbox, local: { ...inbox.local, sessions: questions }, rest: { inbox: [] } } satisfies World
