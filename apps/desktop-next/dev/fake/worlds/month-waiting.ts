import type { World } from '../world'
import gives from './month-gives'
import offered from './month-offered'

// Somebody who came through a friend's link and works in a company: their month waits in their own space.

export default { ...offered, rest: { ...offered.rest, ...gives.rest, org: { id: 'org_acme' }, ownMonth: { state: 'offered', planName: 'Plus' } } } satisfies World
