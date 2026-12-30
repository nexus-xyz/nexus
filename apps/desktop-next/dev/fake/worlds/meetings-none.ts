import type { World } from '../world'
import base from './meetings'

// Nothing in the calendar, and no notes yet.

export default { ...base, rest: { ...base.rest, meetings: { ...base.rest.meetings, events: [], meetings: [], series: [] } } } satisfies World
