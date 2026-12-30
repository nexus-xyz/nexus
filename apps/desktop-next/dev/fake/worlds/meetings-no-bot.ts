import type { World } from '../world'
import base from './meetings'

// This server cannot send Nexus into a call.

export default { ...base, rest: { ...base.rest, meetings: { ...base.rest.meetings, joins: false } } } satisfies World
