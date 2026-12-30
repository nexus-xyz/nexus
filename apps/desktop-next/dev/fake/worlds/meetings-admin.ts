import type { World } from '../world'
import base from './meetings'

// The organization does not allow Google Calendar.

export default { ...base, rest: { ...base.rest, meetings: { ...base.rest.meetings, calendar: 'unavailable' } } } satisfies World
