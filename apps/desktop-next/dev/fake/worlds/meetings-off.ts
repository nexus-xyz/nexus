import type { World } from '../world'
import base from './meetings'

// This server has no meetings.

export default { ...base, rest: { ...base.rest, meetings: { ...base.rest.meetings, on: null } } } satisfies World
