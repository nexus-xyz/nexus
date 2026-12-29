import type { World } from '../world'
import base from './default'

// Nexus has said that pricing changes on a day.

export default { ...base, rest: { billing: { pricingChange: { effectiveOn: '2027-02-01' } } } } satisfies World
