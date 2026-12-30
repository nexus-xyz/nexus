import type { World } from '../world'
import base from './meetings'

// Google Calendar does not answer.

export default { ...base, rest: { ...base.rest, meetings: { ...base.rest.meetings, calendar: 'failed' } } } satisfies World
