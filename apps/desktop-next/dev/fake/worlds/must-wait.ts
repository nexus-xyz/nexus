import type { World } from '../world'
import usual from './default'

// The same day, with an agent at work that takes no message before its turn ends.
const sessions = usual.local.sessions.map((one) => (one.row.id === 'cs_dark' ? { ...one, row: { ...one.row, agent: 'antigravity' } } : one))
export default { ...usual, local: { ...usual.local, sessions } } satisfies World
