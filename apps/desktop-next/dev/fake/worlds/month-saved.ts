import type { World } from '../world'
import waiting from './month-waiting'

// This month's free ones are all taken: theirs starts later.

export default { ...waiting, rest: { ...waiting.rest, ownMonth: { state: 'waits', planName: 'Plus', startsFrom: '2027-02-01T00:00:00Z' } } } satisfies World
