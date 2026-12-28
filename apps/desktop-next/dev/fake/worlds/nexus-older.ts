import type { World } from '../world'
import base from './default'

// An agent service from before it kept the key of a question: it tells of one only together with its answer.
export default { ...base, rest: { ...(base as World).rest, nexus: { unanswered: undefined } } } satisfies World
