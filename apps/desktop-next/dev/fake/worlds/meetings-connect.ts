import type { World } from '../world'
import base from './meetings'

// The person's Google Calendar is not connected.

export default { ...base, rest: { ...base.rest, meetings: { ...base.rest.meetings, calendar: 'not_connected' } } } satisfies World
