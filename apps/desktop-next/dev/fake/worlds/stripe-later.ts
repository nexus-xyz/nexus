import type { World } from '../world'
import base from './billing-no-card'

// A card that is saved on Stripe's page reaches Nexus a moment after the person was sent there.

export default { ...base, rest: { billing: { ...base.rest.billing, stripeLater: true } } } satisfies World
